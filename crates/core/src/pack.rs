//! A submission before encryption: a message, files, and the key to reply to.
//!
//! Layout: `VALIJA\x01` · u32 BE header length · JSON header · file bytes · zero padding.
//! The total is padded up to the next size bucket, so a 3 KB note and a 9 KB note
//! produce ciphertexts of exactly the same length.

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const MAGIC: &[u8; 7] = b"VALIJA\x01";
/// Smallest bucket: 64 KiB. Each next bucket is four times larger.
pub const MIN_BUCKET: usize = 64 * 1024;
/// Largest package accepted: 256 MiB.
pub const MAX_PACKAGE: usize = 256 * 1024 * 1024;
/// Most files in one package. Decoding refuses more, so a package cannot hang the reader.
pub const MAX_FILES: usize = 1000;
/// Largest JSON header (it carries the message): 1 MiB.
pub const MAX_HEADER: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Package {
    pub message: String,
    pub files: Vec<PackedFile>,
    /// age recipient the newsroom uses to answer (derived from the source's codename).
    pub reply_to: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Header {
    v: u8,
    message: String,
    files: Vec<FileEntry>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    reply_to: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct FileEntry {
    name: String,
    size: u64,
}

/// The padded size for `len` bytes of content.
pub fn bucket(len: usize) -> Result<usize> {
    let mut b = MIN_BUCKET;
    while b < len {
        b *= 4;
    }
    if b > MAX_PACKAGE {
        return Err(Error::TooLarge(len, MAX_PACKAGE));
    }
    Ok(b)
}

/// Checks, before reading anything, that files of these sizes and a message of this
/// length fit in one package. The JSON header is estimated generously.
pub fn check_fits(file_sizes: &[u64], message_len: usize) -> Result<()> {
    if file_sizes.len() > MAX_FILES {
        return Err(Error::Invalid("too many files (the limit is 1000)"));
    }
    let header = 64 + message_len.saturating_mul(6) + file_sizes.len() * (32 + 120 * 6);
    if header > MAX_HEADER {
        return Err(Error::Invalid("the message is too long"));
    }
    let total = file_sizes.iter().fold(MAGIC.len() as u64 + 4 + header as u64, |a, &b| a.saturating_add(b));
    let total = usize::try_from(total).unwrap_or(usize::MAX);
    bucket(total).map(|_| ())
}

/// Invisible or look-alike characters: controls, format characters (bidi overrides such
/// as U+202E, zero-width spaces), line and paragraph separators, and any space that is
/// not the plain ASCII one. They let "factura\u{202E}fdp.exe" pass for a PDF.
fn deceptive(c: char) -> bool {
    use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};
    c.is_control()
        || (c.is_whitespace() && c != ' ')
        || matches!(c.general_category(), GeneralCategory::Format | GeneralCategory::LineSeparator | GeneralCategory::ParagraphSeparator | GeneralCategory::SpaceSeparator if c != ' ')
}

/// Device names Windows reserves in any folder, with or without extension.
fn reserved_on_windows(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let mut chars = stem.chars();
    let prefix: String = chars.by_ref().take(3).collect();
    let last: Vec<char> = chars.collect();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (matches!(prefix.as_str(), "COM" | "LPT") && last.len() == 1 && (last[0].is_ascii_digit() || matches!(last[0], '¹' | '²' | '³')))
}

/// Keeps only the last path component and characters that are safe on every system.
pub fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base.chars().filter(|&c| !deceptive(c) && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')).collect();
    // Leading dots hide files; trailing dots and spaces are dropped by Windows and hide
    // the real extension.
    let cleaned: String = cleaned.trim_matches(['.', ' ']).chars().take(120).collect();
    let cleaned = cleaned.trim_matches(['.', ' ']);
    if cleaned.is_empty() {
        "archivo".into()
    } else if reserved_on_windows(cleaned) {
        format!("_{cleaned}")
    } else {
        cleaned.to_string()
    }
}

/// Creates a new file only the owner can read (0600 on Unix), open for reading and
/// writing. Never overwrites.
pub fn create_private_file(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

/// Creates a folder (and its parents) only the owner can enter (0700 on Unix).
pub fn create_private_dir(path: &std::path::Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(path)
}

impl Package {
    /// Writes the message and the files into `dir`, which must exist. Names were
    /// already reduced to one safe component by [`Package::decode`]; here they are
    /// also made unique, and nothing that is already on disk is ever overwritten.
    /// Files are created readable only by the owner.
    pub fn write_to(&self, dir: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        // Next suffix to try for each name, so many equal names cost O(n), not O(n²).
        let mut next: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut put = |name: &str, bytes: &[u8]| -> std::io::Result<()> {
            let (stem, ext) = match name.rfind('.') {
                Some(i) if i > 0 => (&name[..i], &name[i..]),
                _ => (name, ""),
            };
            let n = next.entry(name.to_string()).or_insert(1);
            loop {
                let candidate = if *n == 1 { name.to_string() } else { format!("{stem}-{n}{ext}") };
                *n += 1;
                match create_private_file(&dir.join(&candidate)) {
                    Ok(mut f) => return f.write_all(bytes),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e),
                }
            }
        };
        if !self.message.trim().is_empty() {
            put("mensaje.txt", self.message.as_bytes())?;
        }
        for f in &self.files {
            put(&safe_name(&f.name), &f.bytes)?;
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        if self.files.len() > MAX_FILES {
            return Err(Error::Invalid("too many files (the limit is 1000)"));
        }
        let header = Header {
            v: 1,
            message: self.message.clone(),
            files: self.files.iter().map(|f| FileEntry { name: safe_name(&f.name), size: f.bytes.len() as u64 }).collect(),
            reply_to: self.reply_to.clone(),
        };
        let h = serde_json::to_vec(&header).map_err(|_| Error::Invalid("header"))?;
        if h.len() > MAX_HEADER {
            return Err(Error::Invalid("the message is too long"));
        }
        let content = MAGIC.len() + 4 + h.len() + self.files.iter().map(|f| f.bytes.len()).sum::<usize>();
        let total = bucket(content)?;
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(h.len() as u32).to_be_bytes());
        out.extend_from_slice(&h);
        for f in &self.files {
            out.extend_from_slice(&f.bytes);
        }
        out.resize(total, 0);
        Ok(out)
    }

    pub fn decode(data: &[u8]) -> Result<Package> {
        if data.len() < MAGIC.len() + 4 || &data[..MAGIC.len()] != MAGIC {
            return Err(Error::NotAPackage);
        }
        let hl = u32::from_be_bytes(data[7..11].try_into().unwrap()) as usize;
        if hl > MAX_HEADER {
            return Err(Error::NotAPackage);
        }
        let body = 11usize.checked_add(hl).filter(|&e| e <= data.len()).ok_or(Error::NotAPackage)?;
        let header: Header = serde_json::from_slice(&data[11..body]).map_err(|_| Error::NotAPackage)?;
        if header.v != 1 || header.files.len() > MAX_FILES {
            return Err(Error::NotAPackage);
        }
        let mut at = body;
        let mut files = Vec::with_capacity(header.files.len());
        for f in header.files {
            let size = usize::try_from(f.size).map_err(|_| Error::NotAPackage)?;
            let end = at.checked_add(size).filter(|&e| e <= data.len()).ok_or(Error::NotAPackage)?;
            files.push(PackedFile { name: safe_name(&f.name), bytes: data[at..end].to_vec() });
            at = end;
        }
        Ok(Package { message: header.message, files, reply_to: header.reply_to })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let p = Package {
            message: "Hola, adjunto el contrato.".into(),
            files: vec![PackedFile { name: "contrato.pdf".into(), bytes: vec![1, 2, 3] }, PackedFile { name: "foto.jpg".into(), bytes: vec![9; 70_000] }],
            reply_to: Some("age1pq1example".into()),
        };
        let enc = p.encode().unwrap();
        assert_eq!(enc.len(), 256 * 1024);
        assert_eq!(Package::decode(&enc).unwrap(), p);
    }

    #[test]
    fn sizes_only_reveal_a_bucket() {
        let small = Package { message: "a".into(), ..Default::default() }.encode().unwrap();
        let big = Package { files: vec![PackedFile { name: "x".into(), bytes: vec![7; 60_000] }], ..Default::default() }.encode().unwrap();
        assert_eq!(small.len(), big.len());
        assert_eq!(bucket(1).unwrap(), 64 * 1024);
        assert_eq!(bucket(64 * 1024 + 1).unwrap(), 256 * 1024);
        assert!(bucket(MAX_PACKAGE + 1).is_err());
    }

    #[test]
    fn names_cannot_escape() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\Users\\maria\\informe.docx"), "informe.docx");
        assert_eq!(safe_name(".bashrc"), "bashrc");
        assert_eq!(safe_name(""), "archivo");
        assert_eq!(safe_name(".."), "archivo");
        assert_eq!(safe_name("/"), "archivo");
        assert_eq!(safe_name("a\u{0}b<c>.txt"), "abc.txt");
    }

    #[test]
    fn names_cannot_deceive() {
        assert_eq!(safe_name("factura\u{202E}fdp.exe"), "facturafdp.exe");
        assert_eq!(safe_name("inv\u{200B}oice.pdf"), "invoice.pdf");
        assert_eq!(safe_name("x\u{2028}y\u{2029}.pdf"), "xy.pdf");
        assert_eq!(safe_name("foto.jpg\u{3000}.app"), "foto.jpg.app");
        assert_eq!(safe_name("a\u{a0}b\u{feff}\u{2066}.pdf"), "ab.pdf");
        assert_eq!(safe_name("informe.pdf."), "informe.pdf");
        assert_eq!(safe_name("informe.pdf . . "), "informe.pdf");
        assert_eq!(safe_name("mi informe.pdf"), "mi informe.pdf");
        assert_eq!(safe_name("CON"), "_CON");
        assert_eq!(safe_name("NUL.txt"), "_NUL.txt");
        assert_eq!(safe_name("aux.pdf"), "_aux.pdf");
        assert_eq!(safe_name("com1"), "_com1");
        assert_eq!(safe_name("LPT9.tar.gz"), "_LPT9.tar.gz");
        assert_eq!(safe_name("COM¹"), "_COM¹");
        assert_eq!(safe_name("CONTRATO.pdf"), "CONTRATO.pdf");
        assert_eq!(safe_name("COM10"), "COM10");
        assert_eq!(safe_name("año.pdf"), "año.pdf");
    }

    #[test]
    fn too_many_files_or_too_big_a_header_are_refused() {
        let many = Package { files: vec![PackedFile { name: "a".into(), bytes: vec![] }; MAX_FILES + 1], ..Default::default() };
        assert!(many.encode().is_err());
        assert!(check_fits(&vec![0; MAX_FILES + 1], 0).is_err());
        assert!(check_fits(&[MAX_PACKAGE as u64], 0).is_err());
        assert!(check_fits(&[10 << 20, 10 << 20], 100).is_ok());
        // Crafted by hand, as an attacker would.
        let entries = vec![r#"{"name":"","size":0}"#; MAX_FILES + 1].join(",");
        let h = format!(r#"{{"v":1,"message":"","files":[{entries}]}}"#);
        let mut p = MAGIC.to_vec();
        p.extend_from_slice(&(h.len() as u32).to_be_bytes());
        p.extend_from_slice(h.as_bytes());
        p.resize(bucket(p.len()).unwrap(), 0);
        assert!(Package::decode(&p).is_err());
        let mut p = MAGIC.to_vec();
        p.extend_from_slice(&((MAX_HEADER + 1) as u32).to_be_bytes());
        p.resize(4 << 20, b' ');
        assert!(Package::decode(&p).is_err());
    }

    #[test]
    fn write_to_is_linear_and_private() {
        let dir = tempfile::tempdir().unwrap();
        let p = Package { files: vec![PackedFile { name: String::new(), bytes: vec![] }; MAX_FILES], ..Default::default() };
        let p = Package::decode(&p.encode().unwrap()).unwrap();
        let t = std::time::Instant::now();
        p.write_to(dir.path()).unwrap();
        assert!(t.elapsed() < std::time::Duration::from_secs(5), "{:?}", t.elapsed());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), MAX_FILES);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join("archivo-7")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            let sub = dir.path().join("a/b");
            create_private_dir(&sub).unwrap();
            assert_eq!(std::fs::metadata(&sub).unwrap().permissions().mode() & 0o777, 0o700);
        }
    }

    #[test]
    fn garbage_is_rejected_without_panicking() {
        assert!(Package::decode(b"").is_err());
        assert!(Package::decode(b"VALIJA\x01\xff\xff\xff\xff").is_err());
        let h = br#"{"v":1,"message":"x","files":[{"name":"a","size":99999999999}]}"#;
        let mut p = MAGIC.to_vec();
        p.extend_from_slice(&(h.len() as u32).to_be_bytes());
        p.extend_from_slice(h);
        p.resize(1000, 0);
        assert!(Package::decode(&p).is_err());
    }

    #[test]
    fn write_to_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.pdf"), b"mine").unwrap();
        let p = Package {
            message: "hola".into(),
            files: vec![
                PackedFile { name: "mensaje.txt".into(), bytes: b"x".to_vec() },
                PackedFile { name: "a.pdf".into(), bytes: b"1".to_vec() },
                PackedFile { name: "a.pdf".into(), bytes: b"2".to_vec() },
                PackedFile { name: "../../a.pdf".into(), bytes: b"3".to_vec() },
            ],
            reply_to: None,
        };
        let p = Package::decode(&p.encode().unwrap()).unwrap();
        p.write_to(dir.path()).unwrap();
        let read = |n: &str| std::fs::read(dir.path().join(n)).unwrap();
        assert_eq!(read("a.pdf"), b"mine");
        assert_eq!(read("mensaje.txt"), b"hola");
        assert_eq!(read("mensaje-2.txt"), b"x");
        assert_eq!(read("a-2.pdf"), b"1");
        assert_eq!(read("a-3.pdf"), b"2");
        assert_eq!(read("a-4.pdf"), b"3");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 6);
    }
}
