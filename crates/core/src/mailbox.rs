//! The newsroom's mailbox on disk. Everything in it is encrypted:
//!
//! ```text
//! config.json            name and public key (not secret)
//! key.age                the private key, encrypted with the newsroom's passphrase
//! inbox/<id>.age         submissions, encrypted to the newsroom
//! replies/<token>/<id>.age   answers, encrypted to the source's codename key
//! ```
//!
//! Accepting a submission needs no secret, so the process facing the network (or a
//! relay run by a partner organisation) never holds a key that can read anything.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use age::secrecy::ExposeSecret;
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::codename::{self, Derived};
use crate::crypto::{self, MailboxIdentity, Recipient};
use crate::pack::{self, Package};
use crate::{Error, Result};

/// The largest frame: the largest bucket plus the fixed framing overhead.
pub const MAX_UPLOAD: usize = pack::MAX_PACKAGE + crypto::WIRE_OVERHEAD;
/// Most replies kept per source, so a token cannot be used to fill the disk.
pub const MAX_REPLIES: usize = 200;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Config {
    pub name: String,
    pub recipient: String,
    #[serde(default)]
    pub onion: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub id: String,
    pub size: u64,
}

pub struct Store {
    root: PathBuf,
    pub config: Config,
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
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

impl Store {
    pub fn create(root: &Path, name: &str, passphrase: &str) -> Result<(Store, MailboxIdentity)> {
        if root.join("config.json").exists() {
            return Err(Error::Invalid("a mailbox already exists here"));
        }
        if passphrase.chars().count() < 12 {
            return Err(Error::Invalid("the passphrase must have at least 12 characters"));
        }
        fs::create_dir_all(root.join("inbox"))?;
        fs::create_dir_all(root.join("replies"))?;
        let id = MailboxIdentity::generate();
        let sealed = crypto::seal_with_passphrase(id.to_secret_string().expose_secret().as_bytes(), passphrase)?;
        write_private(&root.join("key.age"), &sealed)?;
        let config = Config { name: name.trim().chars().take(80).collect(), recipient: id.recipient().to_string(), onion: None };
        write_private(&root.join("config.json"), &serde_json::to_vec_pretty(&config).unwrap())?;
        Ok((Store { root: root.to_path_buf(), config }, id))
    }

    pub fn open(root: &Path) -> Result<Store> {
        let raw = fs::read(root.join("config.json"))?;
        let config: Config = serde_json::from_slice(&raw).map_err(|_| Error::Invalid("config.json"))?;
        Recipient::parse(&config.recipient)?;
        Ok(Store { root: root.to_path_buf(), config })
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

    /// Stores an upload. Only checks that it is a plausible age file of acceptable size.
    pub fn accept(&self, data: &[u8]) -> Result<String> {
        if data.len() > MAX_UPLOAD {
            return Err(Error::TooLarge(data.len(), MAX_UPLOAD));
        }
        if !crypto::looks_encrypted(data) {
            return Err(Error::Invalid("not an encrypted package"));
        }
        let id = random_id();
        write_private(&self.root.join("inbox").join(format!("{id}.age")), data)?;
        Ok(id)
    }

    pub fn list(&self) -> Result<Vec<Entry>> {
        let mut out = vec![];
        for e in fs::read_dir(self.root.join("inbox"))? {
            let e = e?;
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(id) = name.strip_suffix(".age").filter(|i| is_id(i)) {
                out.push(Entry { id: id.to_string(), size: e.metadata()?.len() });
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    pub fn read(&self, id: &str, key: &MailboxIdentity) -> Result<Package> {
        if !is_id(id) {
            return Err(Error::Invalid("id"));
        }
        let c = fs::read(self.root.join("inbox").join(format!("{id}.age")))?;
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
        let r = Recipient::parse(to.reply_to.as_deref().ok_or(Error::Invalid("this source did not ask for replies"))?)?;
        let token = codename::token_for(&r);
        let dir = self.root.join("replies").join(&token);
        fs::create_dir_all(&dir)?;
        if fs::read_dir(&dir)?.count() >= MAX_REPLIES {
            return Err(Error::Invalid("too many replies for this source"));
        }
        let body = Package { message: text.to_string(), ..Default::default() }.encode()?;
        write_private(&dir.join(format!("{}.age", random_id())), &crypto::seal(&body, &r)?)?;
        Ok(())
    }

    /// Encrypted replies for a token. Public: only the codename holder can read them.
    pub fn replies(&self, token: &str) -> Result<Vec<Vec<u8>>> {
        if !is_id(token) {
            return Err(Error::Invalid("token"));
        }
        let dir = self.root.join("replies").join(token);
        let mut names: Vec<_> = match fs::read_dir(&dir) {
            Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "age")).collect(),
            Err(_) => return Ok(vec![]),
        };
        names.sort();
        names.iter().map(|p| fs::read(p).map_err(Error::from)).collect()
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
