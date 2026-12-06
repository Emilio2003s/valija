//! Before packing: remove what each file says about its author, with the cleaning engine (crates/clean).

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Status {
    /// Metadata was found and removed; the cleaned copy was checked again.
    Cleaned { removed: usize },
    /// A supported format with nothing to remove.
    AlreadyClean,
    /// The cleaning engine does not know this format: the file goes as it is.
    Unsupported,
    /// The file could not be cleaned safely (damaged, encrypted, or data left over).
    Failed { reason: String },
}

impl Status {
    /// Whether the file goes out cleaned and checked. Anything else must only be sent
    /// after the source explicitly accepts the risk.
    pub fn is_clean(&self) -> bool {
        matches!(self, Status::Cleaned { .. } | Status::AlreadyClean)
    }
}

/// What a file that was not cleaned may still say about its author.
pub const UNCLEAN_RISK: &str = "it may still carry the GPS location where it was made, the author's name, the device and its serial number, dates and edit history";

#[derive(Debug, Clone)]
pub struct Prepared {
    pub name: String,
    pub bytes: Vec<u8>,
    pub status: Status,
}

/// A name that says nothing: "archivo-1.pdf". The extension is kept so it opens.
pub fn neutral_name(index: usize, original: &str) -> String {
    let base = crate::pack::safe_name(original);
    let ext = base.rsplit_once('.').map(|(_, e)| e).filter(|e| !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()));
    match ext {
        Some(e) => format!("archivo-{}.{}", index + 1, e.to_ascii_lowercase()),
        None => format!("archivo-{}", index + 1),
    }
}

#[cfg(feature = "limpieza")]
pub fn prepare(name: &str, bytes: &[u8]) -> Prepared {
    use valija_clean as sr;
    let name = crate::pack::safe_name(name);
    match sr::clean_verified(bytes) {
        Ok((before, out, after)) => {
            let status = if !after.is_clean() {
                Status::Failed { reason: "some data could not be removed".into() }
            } else if before.findings.is_empty() {
                Status::AlreadyClean
            } else {
                Status::Cleaned { removed: before.findings.len() }
            };
            let bytes = if matches!(status, Status::AlreadyClean) { bytes.to_vec() } else { out };
            Prepared { name, bytes, status }
        }
        Err(sr::Error::Unsupported) => Prepared { name, bytes: bytes.to_vec(), status: Status::Unsupported },
        Err(e) => Prepared { name, bytes: bytes.to_vec(), status: Status::Failed { reason: format!("{e:?}") } },
    }
}

#[cfg(not(feature = "limpieza"))]
pub fn prepare(name: &str, bytes: &[u8]) -> Prepared {
    Prepared { name: crate::pack::safe_name(name), bytes: bytes.to_vec(), status: Status::Unsupported }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_names() {
        assert_eq!(neutral_name(0, "Contrato Alcalde.PDF"), "archivo-1.pdf");
        assert_eq!(neutral_name(2, "notas"), "archivo-3");
        assert_eq!(neutral_name(0, "x.tar.gz"), "archivo-1.gz");
        assert_eq!(neutral_name(0, "evil.p<h>p"), "archivo-1.php");
    }

    #[cfg(feature = "limpieza")]
    #[test]
    fn cleans_with_the_engine() {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let photo = std::fs::read(fixtures.join("photo.jpg")).unwrap();
        let p = prepare("photo.jpg", &photo);
        assert!(matches!(p.status, Status::Cleaned { removed } if removed > 0), "{:?}", p.status);
        for s in ["María", "ACME", "Cuenca"] {
            assert!(!p.bytes.windows(s.len()).any(|w| w == s.as_bytes()), "leaks {s}");
        }
        let again = prepare("photo.jpg", &p.bytes);
        assert_eq!(again.status, Status::AlreadyClean);
        assert_eq!(prepare("notas.txt", b"hola").status, Status::Unsupported);
    }
}
