//! The newsroom's mailbox on disk. Everything in it is encrypted:
//!
//! ```text
//! config.json            name and public key (not secret)
//! key.age                the private key, encrypted with the newsroom's passphrase
//! inbox/<id>.age         submissions, encrypted to the newsroom
//! incoming/<id>.part      uploads still arriving (streamed to disk, never held in memory)
//! replies/<token>/<id>.age   answers, encrypted to the source's codename key
//! ```
//!
//! Folders are created 0700 and files 0600 on Unix. The inbox has a total quota, and the
//! mailbox always leaves part of the disk free, so nobody can fill the disk with uploads.
//!
//! Accepting a submission needs no secret, so the process facing the network (or a
//! relay run by a partner organisation) never holds a key that can read anything.

use std::fs;
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use age::secrecy::ExposeSecret;
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::codename::{self, Derived};
use crate::crypto::{self, MailboxIdentity, Recipient};
use crate::pack::{self, Package};
use crate::{Error, Result};

/// The largest frame: the largest bucket in its frame.
pub const MAX_UPLOAD: usize = pack::MAX_PACKAGE + (crypto::WIRE_OVERHEAD + 16 * (pack::MAX_PACKAGE / (64 * 1024)));
/// Most replies kept per source, so a token cannot be used to fill the disk.
pub const MAX_REPLIES: usize = 200;
/// Default total size of the inbox: 2 GiB.
pub const DEFAULT_QUOTA_MIB: u64 = 2048;
/// Default disk space the mailbox never uses: 1 GiB.
pub const DEFAULT_RESERVE_MIB: u64 = 1024;

fn default_quota() -> u64 {
    DEFAULT_QUOTA_MIB
}
fn default_reserve() -> u64 {
    DEFAULT_RESERVE_MIB
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Config {
    pub name: String,
    pub recipient: String,
    #[serde(default)]
    pub onion: Option<String>,
    /// Most MiB the inbox may hold. When full, uploads are refused until the newsroom
    /// saves and deletes what arrived. Edit config.json to change it.
    #[serde(default = "default_quota")]
    pub quota_mib: u64,
    /// MiB of free disk the mailbox never takes, whatever the quota says.
    #[serde(default = "default_reserve")]
    pub reserve_mib: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: String,
    pub size: u64,
}

pub struct Store {
    root: PathBuf,
    pub config: Config,
    /// Bytes promised to uploads still arriving, counted against the quota and the disk.
    reserved: Arc<Mutex<u64>>,
}

fn random_id() -> String {
    let mut b = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut b);
    hex::encode(b)
}

fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Writes through a temporary file and a rename, with owner-only permissions.
fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = pack::create_private_file(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Bytes the current user may still write on the disk that holds `path`.
#[cfg(unix)]
#[allow(clippy::unnecessary_cast)] // the field types differ between Unix systems
fn free_space(path: &Path) -> std::io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
    // SAFETY: statvfs only writes into the struct we pass; `c` is a valid C string.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok((s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
}

#[cfg(windows)]
fn free_space(path: &Path) -> std::io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    // SAFETY: `wide` is NUL-terminated; the API writes one u64 we own; the others are optional.
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
    };
    if ok == 0 { Err(std::io::Error::last_os_error()) } else { Ok(free) }
}

#[cfg(not(any(unix, windows)))]
fn free_space(_: &Path) -> std::io::Result<u64> {
    Ok(u64::MAX)
}

/// The `.age` files of a folder, oldest first (by arrival on this disk). The order says
/// nothing outside: nobody but the mailbox sees the times.
fn age_files_by_arrival(dir: &Path) -> std::io::Result<Vec<(PathBuf, fs::Metadata)>> {
    let mut out = vec![];
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if p.extension().is_some_and(|x| x == "age") {
            out.push((p, e.metadata()?));
        }
    }
    out.sort_by(|a, b| a.1.modified().ok().cmp(&b.1.modified().ok()).then_with(|| a.0.cmp(&b.0)));
    Ok(out)
}

/// Tightens a folder to 0700 if it was created more open by an older version.
fn tighten(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = fs::metadata(dir)
            && m.is_dir()
            && m.permissions().mode() & 0o077 != 0
        {
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// An upload being written to disk as it arrives. Dropping it before [`Upload::finish`]
/// deletes what was written and frees its share of the quota.
pub struct Upload {
    file: fs::File,
    part: PathBuf,
    inbox: PathBuf,
    declared: u64,
    written: u64,
    reserved: Arc<Mutex<u64>>,
    done: bool,
}

impl Upload {
    /// Appends the next piece. Refuses more bytes than were announced.
    pub fn write(&mut self, data: &[u8]) -> Result<()> {
        let end = self.written + data.len() as u64;
        if end > self.declared {
            return Err(Error::TooLarge(end as usize, self.declared as usize));
        }
        self.file.write_all(data)?;
        self.written = end;
        Ok(())
    }

    /// Checks the whole frame (size, framing, age header) and moves it into the inbox.
    pub fn finish(mut self) -> Result<String> {
        if self.written != self.declared {
            return Err(Error::Invalid("the upload was not received in full"));
        }
        self.file.sync_all()?;
        self.file.rewind()?;
        crypto::check_frame(std::io::BufReader::new(&self.file), self.declared as usize)?;
        let id = random_id();
        fs::rename(&self.part, self.inbox.join(format!("{id}.age")))?;
        self.done = true;
        Ok(id)
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        if !self.done {
            let _ = fs::remove_file(&self.part);
        }
        let mut r = self.reserved.lock().unwrap_or_else(|p| p.into_inner());
        *r = r.saturating_sub(self.declared);
    }
}

impl Store {
    pub fn create(root: &Path, name: &str, passphrase: &str) -> Result<(Store, MailboxIdentity)> {
        if root.join("config.json").exists() {
            return Err(Error::Invalid("a mailbox already exists here"));
        }
        if passphrase.chars().count() < 12 {
            return Err(Error::Invalid("the passphrase must have at least 12 characters"));
        }
        pack::create_private_dir(&root.join("inbox"))?;
        pack::create_private_dir(&root.join("incoming"))?;
        pack::create_private_dir(&root.join("replies"))?;
        let id = MailboxIdentity::generate();
        let sealed = crypto::seal_with_passphrase(id.to_secret_string().expose_secret().as_bytes(), passphrase)?;
        write_private(&root.join("key.age"), &sealed)?;
        let config = Config {
            name: name.trim().chars().take(80).collect(),
            recipient: id.recipient().to_string(),
            onion: None,
            quota_mib: DEFAULT_QUOTA_MIB,
            reserve_mib: DEFAULT_RESERVE_MIB,
        };
        write_private(&root.join("config.json"), &serde_json::to_vec_pretty(&config).unwrap())?;
        Ok((Store { root: root.to_path_buf(), config, reserved: Arc::default() }, id))
    }

    pub fn open(root: &Path) -> Result<Store> {
        let raw = match fs::read(root.join("config.json")) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Error::NoMailbox(root.to_path_buf())),
            Err(e) => return Err(e.into()),
        };
        let config: Config = serde_json::from_slice(&raw).map_err(|_| Error::Invalid("config.json"))?;
        Recipient::parse(&config.recipient)?;
        for d in ["inbox", "incoming", "replies"] {
            tighten(&root.join(d));
        }
        Ok(Store { root: root.to_path_buf(), config, reserved: Arc::default() })
    }

    /// Deletes uploads left half-written by a previous run. Call before serving.
    pub fn remove_partial(&self) -> Result<()> {
        let dir = self.root.join("incoming");
        if dir.exists() {
            for e in fs::read_dir(&dir)? {
                let p = e?.path();
                if p.extension().is_some_and(|x| x == "part") {
                    fs::remove_file(p)?;
                }
            }
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn recipient(&self) -> Result<Recipient> {
        Recipient::parse(&self.config.recipient)
    }

    pub fn set_onion(&mut self, onion: &str) -> Result<()> {
        if self.config.onion.as_deref() != Some(onion) {
            self.config.onion = Some(onion.to_string());
            let p = self.root.join("config.json");
            let _ = fs::remove_file(p.with_extension("tmp"));
            fs::remove_file(&p)?;
            write_private(&p, &serde_json::to_vec_pretty(&self.config).unwrap())?;
        }
        Ok(())
    }

    pub fn unlock(&self, passphrase: &str) -> Result<MailboxIdentity> {
        let sealed = fs::read(self.root.join("key.age"))?;
        let plain = zeroize::Zeroizing::new(crypto::open_with_passphrase(&sealed, passphrase)?);
        let s = std::str::from_utf8(&plain).map_err(|_| Error::Invalid("key"))?;
        let id = MailboxIdentity::parse(s)?;
        if id.recipient().to_string() != self.config.recipient {
            return Err(Error::Invalid("the key does not match this mailbox"));
        }
        Ok(id)
    }

    /// Starts an upload of exactly `len` bytes, announced before any byte arrives. Refuses
    /// sizes that no frame has, and uploads that would pass the quota or eat into the
    /// disk reserve (counting the uploads still arriving).
    pub fn begin_upload(&self, len: u64) -> Result<Upload> {
        let size = usize::try_from(len).unwrap_or(usize::MAX);
        if size > MAX_UPLOAD {
            return Err(Error::TooLarge(size, MAX_UPLOAD));
        }
        if crypto::frame_bucket(size).is_none() {
            return Err(Error::Invalid("not an encrypted package"));
        }
        let mut reserved = self.reserved.lock().unwrap_or_else(|p| p.into_inner());
        let used: u64 = age_files_by_arrival(&self.root.join("inbox"))?.iter().map(|(_, m)| m.len()).sum();
        let quota = self.config.quota_mib.saturating_mul(1 << 20);
        let reserve = self.config.reserve_mib.saturating_mul(1 << 20);
        let after = used.saturating_add(*reserved).saturating_add(len);
        if after > quota || free_space(&self.root)? < reserve.saturating_add(*reserved).saturating_add(len) {
            return Err(Error::Full);
        }
        let incoming = self.root.join("incoming");
        pack::create_private_dir(&incoming)?;
        let part = incoming.join(format!("{}.part", random_id()));
        let file = pack::create_private_file(&part)?;
        *reserved += len;
        Ok(Upload { file, part, inbox: self.root.join("inbox"), declared: len, written: 0, reserved: self.reserved.clone(), done: false })
    }

    /// Stores an upload held in memory (tests, tools). The server streams with [`Store::begin_upload`].
    pub fn accept(&self, data: &[u8]) -> Result<String> {
        let mut up = self.begin_upload(data.len() as u64)?;
        up.write(data)?;
        up.finish()
    }

    /// What arrived, oldest first.
    pub fn list(&self) -> Result<Vec<Entry>> {
        let mut out = vec![];
        for (p, m) in age_files_by_arrival(&self.root.join("inbox"))? {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            if let Some(id) = name.strip_suffix(".age").filter(|i| is_id(i)) {
                out.push(Entry { id: id.to_string(), size: m.len() });
            }
        }
        Ok(out)
    }

    pub fn read(&self, id: &str, key: &MailboxIdentity) -> Result<Package> {
        if !is_id(id) {
            return Err(Error::NoSubmission);
        }
        let c = match fs::read(self.root.join("inbox").join(format!("{id}.age"))) {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Error::NoSubmission),
            Err(e) => return Err(e.into()),
        };
        let plain = zeroize::Zeroizing::new(crypto::open(&c, key)?);
        Package::decode(&plain)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        if !is_id(id) {
            return Err(Error::Invalid("id"));
        }
        fs::remove_file(self.root.join("inbox").join(format!("{id}.age")))?;
        Ok(())
    }

    /// Answers the source of a package. The text is padded and encrypted to the source.
    pub fn reply(&self, to: &Package, text: &str) -> Result<()> {
        if text.trim().is_empty() {
            return Err(Error::Invalid("the reply is empty"));
        }
        let r = Recipient::parse(to.reply_to.as_deref().ok_or(Error::Invalid("this source did not ask for replies"))?)?;
        let dir = self.root.join("replies").join(codename::token_for(&r));
        pack::create_private_dir(&dir)?;
        let body = Package { message: text.to_string(), ..Default::default() }.encode()?;
        let sealed = crypto::seal(&body, &r)?;
        // Count and write under a lock, so replies sent at once (by several processes too)
        // cannot pass the limit.
        let lock = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lock"))?;
        lock.lock()?;
        if age_files_by_arrival(&dir)?.len() >= MAX_REPLIES {
            return Err(Error::Invalid("too many replies for this source: delete old ones first"));
        }
        write_private(&dir.join(format!("{}.age", random_id())), &sealed)?;
        Ok(())
    }

    /// Deletes replies: those to the source of `to`, or to every source if `None`, and
    /// only those older than `older_than` if given. Returns how many were deleted.
    pub fn delete_replies(&self, to: Option<&Package>, older_than: Option<Duration>) -> Result<usize> {
        let base = self.root.join("replies");
        let dirs: Vec<PathBuf> = match to {
            Some(p) => {
                let r = Recipient::parse(p.reply_to.as_deref().ok_or(Error::Invalid("this source did not ask for replies"))?)?;
                vec![base.join(codename::token_for(&r))]
            }
            None => fs::read_dir(&base)?.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect(),
        };
        let now = SystemTime::now();
        let mut n = 0;
        for dir in dirs {
            if !dir.exists() {
                continue;
            }
            for (p, m) in age_files_by_arrival(&dir)? {
                let old = match older_than {
                    Some(d) => m.modified().ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|age| age >= d),
                    None => true,
                };
                if old {
                    fs::remove_file(p)?;
                    n += 1;
                }
            }
        }
        Ok(n)
    }

    /// Encrypted replies for a token, oldest first. Public: only the codename holder can read them.
    pub fn replies(&self, token: &str) -> Result<Vec<Vec<u8>>> {
        if !is_id(token) {
            return Err(Error::Invalid("token"));
        }
        match age_files_by_arrival(&self.root.join("replies").join(token)) {
            Ok(list) => list.iter().map(|(p, _)| fs::read(p).map_err(Error::from)).collect(),
            Err(_) => Ok(vec![]),
        }
    }
}

/// Source side: decrypts the replies fetched for a codename.
pub fn open_replies(ciphertexts: &[Vec<u8>], me: &Derived) -> Vec<String> {
    ciphertexts
        .iter()
        .filter_map(|c| crypto::open(c, &me.identity).ok())
        .filter_map(|p| Package::decode(&p).ok())
        .map(|p| p.message)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::PackedFile;

    const PASS: &str = "una frase larga de prueba";

    #[test]
    fn full_flow_source_to_newsroom_and_back() {
        let dir = tempfile::tempdir().unwrap();
        let (store, key) = Store::create(dir.path(), "Diario de Prueba", PASS).unwrap();

        // Source
        let me = codename::derive(&codename::generate()).unwrap();
        let pkg = Package {
            message: "Contrato firmado por el alcalde".into(),
            files: vec![PackedFile { name: "contrato-alcalde.pdf".into(), bytes: b"%PDF-1.4 contrato secreto".to_vec() }],
            reply_to: Some(me.recipient.to_string()),
        };
        let upload = crypto::seal(&pkg.encode().unwrap(), &store.recipient().unwrap()).unwrap();

        // Mailbox (no key needed to accept)
        let public = Store::open(dir.path()).unwrap();
        let id = public.accept(&upload).unwrap();

        // Nothing readable on disk.
        for e in walk(dir.path()) {
            let b = fs::read(&e).unwrap();
            for secret in [&b"alcalde"[..], b"contrato", b"Contrato", b"%PDF"] {
                assert!(!b.windows(secret.len()).any(|w| w == secret), "{} leaks {:?}", e.display(), String::from_utf8_lossy(secret));
            }
        }

        // Newsroom
        let unlocked = store.unlock(PASS).unwrap();
        assert_eq!(unlocked.recipient().to_string(), key.recipient().to_string());
        assert_eq!(store.list().unwrap().len(), 1);
        let got = store.read(&id, &unlocked).unwrap();
        assert_eq!(got, pkg);
        store.reply(&got, "Gracias. ¿Puede enviar la segunda página?").unwrap();

        // Source reads replies with only the codename.
        let fetched = public.replies(&me.token).unwrap();
        assert_eq!(open_replies(&fetched, &me), vec!["Gracias. ¿Puede enviar la segunda página?".to_string()]);
        let other = codename::derive(&codename::generate()).unwrap();
        assert!(public.replies(&other.token).unwrap().is_empty());
        assert!(open_replies(&fetched, &other).is_empty());
    }

    #[test]
    fn refuses_junk_bad_ids_and_weak_passphrases() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Store::create(dir.path(), "x", "corta").is_err());
        let (store, _) = Store::create(dir.path(), "x", PASS).unwrap();
        assert!(Store::create(dir.path(), "x", PASS).is_err(), "must not overwrite a mailbox");
        assert!(store.accept(b"hola").is_err());
        assert!(store.read("../config", &MailboxIdentity::generate()).is_err());
        assert!(store.replies("../../etc").is_err());
        assert!(store.delete("..").is_err());
        assert!(matches!(store.unlock("frase equivocada larga"), Err(Error::Passphrase)));
        assert!(matches!(store.read(&"0".repeat(32), &MailboxIdentity::generate()), Err(Error::NoSubmission)));
        assert!(matches!(Store::open(&dir.path().join("no-existe")), Err(Error::NoMailbox(_))));
    }

    fn sealed(store: &Store, msg: &str) -> Vec<u8> {
        let pkg = Package { message: msg.into(), ..Default::default() };
        crypto::seal(&pkg.encode().unwrap(), &store.recipient().unwrap()).unwrap()
    }

    #[test]
    fn junk_with_a_valid_head_is_refused_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = Store::create(dir.path(), "x", PASS).unwrap();
        let real = sealed(&store, "hola");
        let mut junk = real[..18].to_vec();
        junk.extend_from_slice(b"age-encryption.org/v1\n");
        junk.resize(real.len(), 0x41);
        assert!(store.accept(&junk).is_err());
        assert!(store.accept(&real[..real.len() - 1]).is_err());
        assert_eq!(fs::read_dir(dir.path().join("incoming")).unwrap().count(), 0);
        assert!(store.list().unwrap().is_empty());
        assert_eq!(*store.reserved.lock().unwrap(), 0);
    }

    #[test]
    fn quota_counts_what_arrived_and_what_is_arriving() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, _) = Store::create(dir.path(), "x", PASS).unwrap();
        store.config.quota_mib = 1;
        let frame = sealed(&store, "hola");
        let per = 1024 * 1024 / frame.len();
        for _ in 0..per {
            store.accept(&frame).unwrap();
        }
        assert!(matches!(store.accept(&frame), Err(Error::Full)));
        // Room comes back when the newsroom deletes.
        store.delete(&store.list().unwrap()[0].id).unwrap();
        let open = store.begin_upload(frame.len() as u64).unwrap();
        assert!(matches!(store.begin_upload(frame.len() as u64), Err(Error::Full)), "an upload in progress holds its room");
        drop(open);
        store.accept(&frame).unwrap();
        // A disk reserve larger than the disk refuses everything.
        store.config.quota_mib = u64::MAX;
        store.config.reserve_mib = u64::MAX >> 20;
        store.delete(&store.list().unwrap()[0].id).unwrap();
        assert!(matches!(store.accept(&frame), Err(Error::Full)));
    }

    #[test]
    fn replies_are_limited_ordered_and_can_be_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let (store, key) = Store::create(dir.path(), "x", PASS).unwrap();
        let me = codename::derive(&codename::generate()).unwrap();
        let pkg = Package { message: "x".into(), files: vec![], reply_to: Some(me.recipient.to_string()) };
        let id = store.accept(&crypto::seal(&pkg.encode().unwrap(), &store.recipient().unwrap()).unwrap()).unwrap();
        let got = store.read(&id, &key).unwrap();
        assert!(store.reply(&got, "  ").is_err());
        for i in 0..3 {
            store.reply(&got, &format!("r{i}")).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(open_replies(&store.replies(&me.token).unwrap(), &me), vec!["r0", "r1", "r2"]);
        // In parallel, never more than the limit.
        let tdir = dir.path().join("replies").join(&me.token);
        let store = Arc::new(store);
        let handles: Vec<_> = (0..MAX_REPLIES)
            .map(|_| {
                let (s, g) = (store.clone(), got.clone());
                std::thread::spawn(move || s.reply(&g, "otra").is_ok())
            })
            .collect();
        let ok = handles.into_iter().map(|h| h.join().unwrap()).filter(|&b| b).count();
        assert_eq!(ok, MAX_REPLIES - 3);
        assert_eq!(age_files_by_arrival(&tdir).unwrap().len(), MAX_REPLIES);
        assert_eq!(store.delete_replies(Some(&got), Some(Duration::from_secs(3600))).unwrap(), 0);
        assert_eq!(store.delete_replies(Some(&got), None).unwrap(), MAX_REPLIES);
        assert!(store.replies(&me.token).unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn folders_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        Store::create(dir.path(), "x", PASS).unwrap();
        for d in ["inbox", "incoming", "replies"] {
            assert_eq!(fs::metadata(dir.path().join(d)).unwrap().permissions().mode() & 0o777, 0o700, "{d}");
        }
        // Mailboxes made by older versions are tightened when opened.
        fs::set_permissions(dir.path().join("inbox"), fs::Permissions::from_mode(0o755)).unwrap();
        Store::open(dir.path()).unwrap();
        assert_eq!(fs::metadata(dir.path().join("inbox")).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn wrong_key_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = Store::create(dir.path(), "x", PASS).unwrap();
        let pkg = Package { message: "hola".into(), ..Default::default() };
        let id = store.accept(&crypto::seal(&pkg.encode().unwrap(), &store.recipient().unwrap()).unwrap()).unwrap();
        assert!(store.read(&id, &MailboxIdentity::generate()).is_err());
    }

    fn walk(p: &Path) -> Vec<PathBuf> {
        let mut out = vec![];
        for e in fs::read_dir(p).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() { out.extend(walk(&path)) } else { out.push(path) }
        }
        out
    }
}
