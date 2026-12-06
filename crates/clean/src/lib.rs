//! # Valija cleaning engine
//!
//! Finds and removes the information a file reveals about who made it, where and with
//! what: GPS coordinates, names, device serial numbers, dates, editing history, hidden
//! thumbnails and previous versions.
//!
//! Pixels, audio and video are never re-encoded: only metadata is removed.
//!
//! ```no_run
//! let bytes = std::fs::read("photo.jpg").unwrap();
//! let report = valija_clean::inspect(&bytes).unwrap();
//! let clean = valija_clean::clean(&bytes).unwrap();
//! assert!(valija_clean::inspect(&clean).unwrap().is_clean());
//! ```

mod exifx;
mod image;
mod media;
mod office;
mod pdf;
mod report;
mod xmp;

pub use report::{Error, Finding, Gps, Kind, Report, Result};

/// Supported file families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    Png,
    Webp,
    Gif,
    Pdf,
    /// DOCX, XLSX, PPTX, ODT, ODS, ODP (detected inside the zip).
    Office(&'static str),
    /// MP4, MOV, M4A, 3GP.
    Mp4(&'static str),
    Mp3,
}

impl Format {
    pub fn name(&self) -> &'static str {
        match self {
            Format::Jpeg => "jpeg",
            Format::Png => "png",
            Format::Webp => "webp",
            Format::Gif => "gif",
            Format::Pdf => "pdf",
            Format::Office(k) => k,
            Format::Mp4(k) => k,
            Format::Mp3 => "mp3",
        }
    }
}

/// Recognises the file from its content (never from its name).
pub fn detect(d: &[u8]) -> Option<Format> {
    if d.len() < 4 {
        return None;
    }
    if d.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(Format::Jpeg);
    }
    if d.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(Format::Png);
    }
    if d.len() >= 12 && &d[0..4] == b"RIFF" && &d[8..12] == b"WEBP" {
        return Some(Format::Webp);
    }
    if d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a") {
        return Some(Format::Gif);
    }
    if d[..d.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return Some(Format::Pdf);
    }
    if d.starts_with(b"PK\x03\x04") {
        let entries = office::read_zip(d).ok()?;
        return office::kind_of(&entries).map(Format::Office);
    }
    if d.len() >= 12 {
        let t = &d[4..8];
        if t == b"ftyp" {
            return match media::brand(d) {
                "heic" | "avif" => None,
                b => Some(Format::Mp4(b)),
            };
        }
        if t == b"moov" || t == b"mdat" || t == b"wide" || t == b"free" {
            return Some(Format::Mp4("mov"));
        }
    }
    if d.starts_with(b"ID3") || (d[0] == 0xFF && (d[1] & 0xE6) == 0xE2) {
        return Some(Format::Mp3);
    }
    None
}

/// Lists what the file reveals.
pub fn inspect(d: &[u8]) -> Result<Report> {
    let f = detect(d).ok_or(Error::Unsupported)?;
    inspect_as(d, f)
}

/// Returns a copy of the file without identifying metadata.
pub fn clean(d: &[u8]) -> Result<Vec<u8>> {
    let f = detect(d).ok_or(Error::Unsupported)?;
    clean_as(d, f)
}

pub fn inspect_as(d: &[u8], f: Format) -> Result<Report> {
    let mut rep = Report::new(f.name());
    match f {
        Format::Jpeg => image::jpeg_inspect(d, &mut rep)?,
        Format::Png => image::png_inspect(d, &mut rep)?,
        Format::Webp => image::webp_inspect(d, &mut rep)?,
        Format::Gif => image::gif_inspect(d, &mut rep)?,
        Format::Pdf => pdf::inspect(d, &mut rep)?,
        Format::Office(_) => office::inspect(d, &mut rep)?,
        Format::Mp4(_) => media::inspect(d, &mut rep)?,
        Format::Mp3 => media::mp3_inspect(d, &mut rep)?,
    }
    rep.findings.sort_by(|a, b| a.kind.cmp(&b.kind));
    Ok(rep)
}

pub fn clean_as(d: &[u8], f: Format) -> Result<Vec<u8>> {
    match f {
        Format::Jpeg => image::jpeg_clean(d),
        Format::Png => image::png_clean(d),
        Format::Webp => image::webp_clean(d),
        Format::Gif => image::gif_clean(d),
        Format::Pdf => pdf::clean(d),
        Format::Office(_) => office::clean(d),
        Format::Mp4(_) => media::clean(d),
        Format::Mp3 => media::mp3_clean(d),
    }
}

/// Cleans and re-inspects the result, so applications can show "before" and "after".
pub fn clean_verified(d: &[u8]) -> Result<(Report, Vec<u8>, Report)> {
    let before = inspect(d)?;
    let out = clean(d)?;
    let after = inspect(&out)?;
    Ok((before, out, after))
}
