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

/// Keeps only the last path component and characters that are safe on every system.
pub fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_string();
    let cleaned: String = cleaned.chars().take(120).collect();
    if cleaned.is_empty() { "archivo".into() } else { cleaned }
}

impl Package {
    pub fn encode(&self) -> Result<Vec<u8>> {
        let header = Header {
            v: 1,
            message: self.message.clone(),
            files: self.files.iter().map(|f| FileEntry { name: safe_name(&f.name), size: f.bytes.len() as u64 }).collect(),
            reply_to: self.reply_to.clone(),
        };
        let h = serde_json::to_vec(&header).map_err(|_| Error::Invalid("header"))?;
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
        let body = 11usize.checked_add(hl).filter(|&e| e <= data.len()).ok_or(Error::NotAPackage)?;
        let header: Header = serde_json::from_slice(&data[11..body]).map_err(|_| Error::NotAPackage)?;
        if header.v != 1 {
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
        assert_eq!(safe_name("a\u{0}b<c>.txt"), "abc.txt");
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
}
