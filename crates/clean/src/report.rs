use serde::Serialize;
use std::fmt;

/// Category of a finding, used by user interfaces to explain it in plain language.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// GPS coordinates, place names, addresses.
    Location,
    /// Names, user accounts, initials, owners.
    Person,
    /// Camera / phone / computer make, model, serial numbers.
    Device,
    /// Creation and modification dates.
    Date,
    /// Software, printers, file paths, editing history.
    Software,
    /// Content you cannot see: thumbnails, previous versions, attachments, extra images.
    Hidden,
    /// Anything else that is not needed to display the file.
    Other,
}

/// One piece of information found in a file.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    /// Technical name of the field (e.g. `GPSLatitude`, `dc:creator`).
    pub field: String,
    /// Human readable value, truncated.
    pub value: String,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Gps {
    pub lat: f64,
    pub lon: f64,
}

/// What a file reveals about its author.
#[derive(Serialize, Clone, Debug)]
pub struct Report {
    /// Detected format, e.g. `jpeg`, `pdf`, `docx`.
    pub format: &'static str,
    pub findings: Vec<Finding>,
    /// Decoded location, if any.
    pub gps: Option<Gps>,
}

impl Report {
    pub fn new(format: &'static str) -> Self {
        Report { format, findings: Vec::new(), gps: None }
    }

    /// Adds a finding. Empty values are ignored; long values are truncated.
    pub fn add(&mut self, kind: Kind, field: impl Into<String>, value: impl AsRef<str>) {
        let v = value.as_ref().trim().trim_matches('\0').trim();
        if v.is_empty() {
            return;
        }
        let mut value: String = v.chars().filter(|c| !c.is_control() || *c == '\n').take(300).collect();
        if v.chars().count() > 300 {
            value.push('…');
        }
        let f = Finding { kind, field: field.into(), value };
        if !self.findings.contains(&f) {
            self.findings.push(f);
        }
    }

    /// Merges the findings of an embedded file (e.g. a photo inside a Word document).
    pub fn merge_embedded(&mut self, name: &str, inner: Report) {
        for f in inner.findings {
            self.add(f.kind, format!("{name} → {}", f.field), &f.value);
        }
        if self.gps.is_none() {
            self.gps = inner.gps;
        }
    }

    /// True when nothing identifying was found.
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "code", content = "detail", rename_all = "lowercase")]
pub enum Error {
    /// The file type is not supported.
    Unsupported,
    /// The file is damaged or not what its signature says.
    Malformed(String),
    /// The file is encrypted / password protected.
    Encrypted,
    /// The file contains data we cannot remove safely, so we refuse rather than give a false sense of safety.
    Refused(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unsupported => write!(f, "unsupported file type"),
            Error::Malformed(m) => write!(f, "damaged file: {m}"),
            Error::Encrypted => write!(f, "encrypted file"),
            Error::Refused(m) => write!(f, "cannot be cleaned safely: {m}"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn malformed<T>(msg: &str) -> Result<T> {
    Err(Error::Malformed(msg.to_string()))
}
