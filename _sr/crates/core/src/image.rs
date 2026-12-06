//! JPEG, PNG, WebP and GIF: metadata is removed without re-encoding pixels.
use crate::exifx;
use crate::report::{malformed, Kind, Report, Result};
use crate::xmp;
use std::ops::Range;

const XMP_ID: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const XMP_EXT_ID: &[u8] = b"http://ns.adobe.com/xmp/extension/\0";

fn be16(d: &[u8], p: usize) -> usize {
    u16::from_be_bytes([d[p], d[p + 1]]) as usize
}
fn be32(d: &[u8], p: usize) -> usize {
    u32::from_be_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) as usize
}
fn le32(d: &[u8], p: usize) -> usize {
    u32::from_le_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) as usize
}

fn ascii_id(p: &[u8]) -> String {
    p.iter().take(24).take_while(|b| b.is_ascii_graphic() || **b == b' ').map(|b| *b as char).collect()
}

// ---------------------------------------------------------------- ICC profiles

/// Words found in the names of standard colour profiles. A profile whose name has none of
/// them (e.g. "Juan's monitor") may identify a person or a machine: its name is reported,
/// and cleaning empties the profile's text descriptions. The colour data is never touched.
const STANDARD_ICC: &[&str] = &[
    "srgb", "display p3", "adobe rgb", "prophoto", "rec. 2020", "rec.2020", "rec2020", "bt.2020", "bt.709",
    "rec. 709", "rec.709", "generic", "dci-p3", "dci p3", "p3 d65", "gray gamma", "dot gain", "swop", "fogra",
    "gracol", "japan color", "linear", "camera rgb", "color lcd", "apple rgb", "colormatch", "ecirgb",
    "wide gamut", "acescg", "aces", "uncoated", "coated", "web coated", "iso coated", "psorgb",
];

fn icc_tags(p: &[u8]) -> Vec<([u8; 4], usize, usize)> {
    if p.len() < 132 {
        return Vec::new();
    }
    let n = be32(p, 128).min((p.len() - 132) / 12);
    (0..n)
        .map(|i| {
            let q = 132 + 12 * i;
            (p[q..q + 4].try_into().unwrap(), be32(p, q + 4), be32(p, q + 8))
        })
        .filter(|(_, off, size)| off.checked_add(*size).is_some_and(|e| e <= p.len() && *size >= 12))
        .collect()
}

/// Profile description (`desc` tag, `desc` or `mluc` type).
pub(crate) fn icc_name(p: &[u8]) -> Option<String> {
    let (_, off, size) = icc_tags(p).into_iter().find(|(t, _, _)| t == b"desc")?;
    let tag = &p[off..off + size];
    match &tag[0..4] {
        b"desc" => {
            let n = be32(tag, 8).min(tag.len() - 12);
            Some(String::from_utf8_lossy(&tag[12..12 + n]).trim_end_matches('\0').to_string())
        }
        b"mluc" if tag.len() >= 28 => {
            let (len, at) = (be32(tag, 20), be32(tag, 24));
            let s = tag.get(at..at.checked_add(len)?)?;
            let u: Vec<u16> = s.chunks(2).map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
            Some(String::from_utf16_lossy(&u))
        }
        _ => None,
    }
}

/// Name of a profile that is not a standard one, if any.
fn personal_icc(p: &[u8]) -> Option<String> {
    let name = icc_name(p)?;
    let l = name.trim().to_ascii_lowercase();
    if l.is_empty() || l == "c2" || l == "urgb" || STANDARD_ICC.iter().any(|s| l.contains(s)) {
        None
    } else {
        Some(name)
    }
}

/// Empties the text of the description and device tags of a non-standard profile,
/// keeping every size and offset. Returns false if nothing was changed.
fn icc_scrub(p: &mut [u8]) -> bool {
    if personal_icc(p).is_none() {
        return false;
    }
    for (t, off, size) in icc_tags(p) {
        if !matches!(&t, b"desc" | b"dmnd" | b"dmdd") {
            continue;
        }
        let tag = &mut p[off..off + size];
        match &tag[0..4] {
            b"desc" => {
                // ASCII count 1 (just the terminator); Unicode and ScriptCode parts empty.
                tag[8..].fill(0);
                tag[8..12].copy_from_slice(&1u32.to_be_bytes());
            }
            b"mluc" if tag.len() >= 16 => {
                let n = be32(tag, 8);
                for i in 0..n {
                    let q = 16 + 12 * i;
                    if q + 12 > tag.len() {
                        break;
                    }
                    let (len, at) = (be32(tag, q + 4), be32(tag, q + 8));
                    if let Some(s) = at.checked_add(len).and_then(|e| tag.get_mut(at..e)) {
                        s.fill(0);
                    }
                    tag[q + 4..q + 8].fill(0);
                }
            }
            _ => tag[8..].fill(0),
        }
    }
    p[84..100].fill(0); // profile ID (MD5 of the old content)
    true
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for b in data {
        c ^= *b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

// ---------------------------------------------------------------- JPEG

enum Piece {
    /// Marker segment (whole range, including the FF xx bytes).
    Seg(u8, Range<usize>),
    /// Entropy-coded data after SOS.
    Raw(Range<usize>),
}

/// Splits a JPEG into segments. Returns the pieces and where the image really ends (after EOI).
fn jpeg_walk(d: &[u8]) -> Result<(Vec<Piece>, usize)> {
    if d.len() < 4 || d[0] != 0xFF || d[1] != 0xD8 {
        return malformed("not a JPEG");
    }
    let mut v = vec![Piece::Seg(0xD8, 0..2)];
    let mut p = 2;
    loop {
        if p + 1 >= d.len() {
            // Truncated file without EOI: keep what we have.
            return Ok((v, d.len()));
        }
        if d[p] != 0xFF {
            return malformed("bad JPEG marker");
        }
        while p + 1 < d.len() && d[p + 1] == 0xFF {
            p += 1;
        }
        if p + 1 >= d.len() {
            return Ok((v, d.len()));
        }
        let m = d[p + 1];
        match m {
            0xD9 => {
                v.push(Piece::Seg(m, p..p + 2));
                return Ok((v, p + 2));
            }
            0xD0..=0xD7 | 0x01 => {
                v.push(Piece::Seg(m, p..p + 2));
                p += 2;
                continue;
            }
            _ => {}
        }
        if p + 4 > d.len() {
            return malformed("truncated JPEG segment");
        }
        let len = be16(d, p + 2);
        if len < 2 || p + 2 + len > d.len() {
            return malformed("bad JPEG segment length");
        }
        let end = p + 2 + len;
        v.push(Piece::Seg(m, p..end));
        p = end;
        if m == 0xDA {
            let s = p;
            loop {
                if p + 1 >= d.len() {
                    v.push(Piece::Raw(s..d.len()));
                    return Ok((v, d.len()));
                }
                if d[p] == 0xFF {
                    let n = d[p + 1];
                    if n == 0x00 || (0xD0..=0xD7).contains(&n) {
                        p += 2;
                        continue;
                    }
                    if n == 0xFF {
                        p += 1;
                        continue;
                    }
                    break;
                }
                p += 1;
            }
            v.push(Piece::Raw(s..p));
        }
    }
}

pub(crate) fn jpeg_inspect(d: &[u8], rep: &mut Report) -> Result<()> {
    let (pieces, end) = jpeg_walk(d)?;
    let mut icc = Vec::new();
    for piece in &pieces {
        let Piece::Seg(m, r) = piece else { continue };
        if r.len() < 4 {
            continue;
        }
        let pl = &d[r.start + 4..r.end];
        match *m {
            0xE0 if pl.starts_with(b"JFXX") => rep.add(Kind::Hidden, "JFXX thumbnail", "embedded preview image"),
            0xE0 if pl.starts_with(b"JFIF\0") && pl.len() >= 14 && pl[12] as usize * pl[13] as usize > 0 => {
                rep.add(Kind::Hidden, "JFIF thumbnail", "embedded preview image")
            }
            0xE0 => {}
            0xE1 if pl.starts_with(b"Exif\0\0") => match exifx::parse_tiff(&pl[6..]) {
                Some(e) => exifx::add_exif(rep, &e),
                None => rep.add(Kind::Other, "EXIF", format!("{} bytes", pl.len())),
            },
            0xE1 if pl.starts_with(XMP_ID) => xmp::add_xmp(rep, &pl[XMP_ID.len()..]),
            0xE1 if pl.starts_with(XMP_EXT_ID) => rep.add(Kind::Other, "Extended XMP", format!("{} bytes", pl.len())),
            0xE2 if pl.starts_with(b"ICC_PROFILE\0") => icc.extend_from_slice(pl.get(14..).unwrap_or_default()),
            0xE2 if pl.starts_with(b"MPF\0") => rep.add(Kind::Hidden, "MPF", "additional images (depth map, previews)"),
            0xEB => rep.add(Kind::Other, "APP11 (JUMBF / C2PA)", "content credentials"),
            0xED => rep.add(Kind::Other, "APP13 (IPTC / Photoshop)", format!("{} bytes", pl.len())),
            0xEE if pl.starts_with(b"Adobe") => {}
            0xE1..=0xEF => rep.add(Kind::Other, format!("APP{}", m - 0xE0), format!("{} ({} bytes)", ascii_id(pl), pl.len())),
            0xFE => rep.add(Kind::Other, "Comment", String::from_utf8_lossy(pl)),
            _ => {}
        }
    }
    if let Some(n) = personal_icc(&icc) {
        rep.add(Kind::Other, "ICC profile name", n);
    }
    let padding = |t: &[u8]| t.iter().all(|b| matches!(b, 0 | b'\n' | b'\r' | b' ' | 0xFF));
    if end < d.len() && !padding(&d[end..]) {
        let tail = &d[end..];
        let what = if tail.windows(4).any(|w| w == b"ftyp") {
            "video (Motion Photo / Live Photo)"
        } else if tail.windows(2).any(|w| w == [0xFF, 0xD8]) {
            "additional images"
        } else {
            "unknown data"
        };
        rep.add(Kind::Hidden, "Data after end of image", format!("{what}, {} bytes", tail.len()));
    }
    Ok(())
}

pub(crate) fn jpeg_clean(d: &[u8]) -> Result<Vec<u8>> {
    jpeg_clean_with(d, false)
}

/// For JPEG streams inside PDFs: the viewer ignores orientation and the embedded colour
/// profile (the PDF says the colour space), so only what the decoder needs is kept:
/// JFIF without thumbnail and Adobe APP14 (colour transform of CMYK images).
pub(crate) fn jpeg_clean_embedded(d: &[u8]) -> Result<Vec<u8>> {
    jpeg_clean_with(d, true)
}

fn jpeg_clean_with(d: &[u8], embedded: bool) -> Result<Vec<u8>> {
    let (pieces, _end) = jpeg_walk(d)?;
    // Keep the orientation so the photo is not displayed rotated after cleaning.
    let mut orientation = 1;
    for piece in &pieces {
        if let Piece::Seg(0xE1, r) = piece {
            let pl = &d[r.start + 4..r.end];
            if pl.starts_with(b"Exif\0\0") {
                orientation = exifx::orientation(&pl[6..]).unwrap_or(1);
                break;
            }
        }
    }
    // The colour profile is kept; only the text of a non-standard one is emptied.
    let icc_segs = |pieces: &[Piece]| -> Vec<Range<usize>> {
        pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Seg(0xE2, r) if r.len() >= 18 && d[r.start + 4..r.end].starts_with(b"ICC_PROFILE\0") => Some(r.start + 18..r.end),
                _ => None,
            })
            .collect()
    };
    let segs = icc_segs(&pieces);
    let mut icc: Vec<u8> = segs.iter().flat_map(|r| d[r.clone()].to_vec()).collect();
    let icc_changed = icc_scrub(&mut icc);
    let mut icc_at = 0;
    let mut out = Vec::with_capacity(d.len());
    let mut pending_orientation = orientation > 1 && !embedded;
    for piece in pieces {
        match piece {
            Piece::Raw(r) => out.extend_from_slice(&d[r]),
            Piece::Seg(m, r) => {
                if pending_orientation && m != 0xD8 && m != 0xE0 {
                    let tiff = exifx::minimal_orientation_tiff(orientation);
                    out.extend_from_slice(&[0xFF, 0xE1]);
                    out.extend_from_slice(&((tiff.len() + 8) as u16).to_be_bytes());
                    out.extend_from_slice(b"Exif\0\0");
                    out.extend_from_slice(&tiff);
                    pending_orientation = false;
                }
                let pl = if r.len() >= 4 { &d[r.start + 4..r.end] } else { &[][..] };
                match m {
                    0xE0 => {
                        if pl.starts_with(b"JFIF\0") && pl.len() >= 14 {
                            out.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]);
                            out.extend_from_slice(&pl[..12]);
                            out.extend_from_slice(&[0, 0]); // no thumbnail
                        }
                    }
                    0xE2 if pl.starts_with(b"ICC_PROFILE\0") && !embedded => {
                        if icc_changed && r.len() >= 18 {
                            let n = r.len() - 18;
                            out.extend_from_slice(&d[r.start..r.start + 18]);
                            out.extend_from_slice(&icc[icc_at..icc_at + n]);
                            icc_at += n;
                        } else {
                            out.extend_from_slice(&d[r]);
                        }
                    }
                    0xEE if pl.starts_with(b"Adobe") => out.extend_from_slice(&d[r]),
                    0xE1..=0xEF | 0xFE => {}
                    _ => out.extend_from_slice(&d[r]),
                }
            }
        }
    }
    // Anything after EOI (Motion Photo videos, extra images, vendor trailers) is dropped.
    Ok(out)
}

// ---------------------------------------------------------------- PNG

const PNG_SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
const PNG_KEEP: &[&[u8; 4]] = &[
    b"PLTE", b"tRNS", b"cHRM", b"gAMA", b"iCCP", b"sBIT", b"sRGB", b"cICP", b"mDCV", b"cLLI", b"mDCv",
    b"cLLi", b"bKGD", b"hIST", b"pHYs", b"acTL", b"fcTL", b"fdAT",
];

/// (type, data range, whole chunk range)
fn png_walk(d: &[u8]) -> Result<(Vec<([u8; 4], Range<usize>, Range<usize>)>, usize)> {
    if !d.starts_with(PNG_SIG) {
        return malformed("not a PNG");
    }
    let mut v = Vec::new();
    let mut p = 8;
    while p + 12 <= d.len() {
        let len = be32(d, p);
        let t: [u8; 4] = d[p + 4..p + 8].try_into().unwrap();
        let end = p + 12 + len;
        if end > d.len() {
            return malformed("truncated PNG chunk");
        }
        v.push((t, p + 8..p + 8 + len, p..end));
        p = end;
        if &t == b"IEND" {
            return Ok((v, p));
        }
    }
    malformed("PNG without IEND")
}

fn inflate(data: &[u8]) -> String {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, 1 << 20)
        .map(|v| String::from_utf8_lossy(&v).into_owned())
        .unwrap_or_default()
}

fn text_kind(key: &str) -> Kind {
    match key.to_ascii_lowercase().as_str() {
        "author" | "artist" | "copyright" | "disclaimer" | "owner" => Kind::Person,
        "make" | "model" | "serial" | "source" => Kind::Device,
        "creation time" | "date:create" | "date:modify" | "date:timestamp" => Kind::Date,
        "software" => Kind::Software,
        "location" | "city" | "country" => Kind::Location,
        _ => Kind::Other,
    }
}

pub(crate) fn png_inspect(d: &[u8], rep: &mut Report) -> Result<()> {
    let (chunks, end) = png_walk(d)?;
    for (t, r, _) in &chunks {
        let c = &d[r.clone()];
        match t {
            b"tEXt" => {
                let mut it = c.splitn(2, |b| *b == 0);
                let k = String::from_utf8_lossy(it.next().unwrap_or_default()).into_owned();
                let val: String = it.next().unwrap_or_default().iter().map(|b| *b as char).collect();
                add_png_text(rep, &k, &val);
            }
            b"zTXt" => {
                let mut it = c.splitn(2, |b| *b == 0);
                let k = String::from_utf8_lossy(it.next().unwrap_or_default()).into_owned();
                let rest = it.next().unwrap_or_default();
                add_png_text(rep, &k, &inflate(rest.get(1..).unwrap_or_default()));
            }
            b"iTXt" => {
                let parts: Vec<&[u8]> = c.splitn(2, |b| *b == 0).collect();
                let k = String::from_utf8_lossy(parts.first().copied().unwrap_or_default()).into_owned();
                let rest = parts.get(1).copied().unwrap_or_default();
                if rest.len() >= 2 {
                    let compressed = rest[0] == 1;
                    // language\0 translated keyword\0 text
                    let tail = &rest[2..];
                    let mut it = tail.splitn(3, |b| *b == 0);
                    let _lang = it.next();
                    let _tk = it.next();
                    let text = it.next().unwrap_or_default();
                    let val = if compressed { inflate(text) } else { String::from_utf8_lossy(text).into_owned() };
                    if k == "XML:com.adobe.xmp" {
                        xmp::add_xmp(rep, val.as_bytes());
                    } else {
                        add_png_text(rep, &k, &val);
                    }
                }
            }
            b"iCCP" => {
                let (name, profile) = png_iccp(c);
                if !neutral_icc_name(&name) {
                    rep.add(Kind::Other, "ICC profile name (PNG)", &name);
                }
                if let Some(n) = personal_icc(&profile) {
                    rep.add(Kind::Other, "ICC profile name", n);
                }
            }
            b"eXIf" => match exifx::parse_tiff(c) {
                Some(e) => exifx::add_exif(rep, &e),
                None => rep.add(Kind::Other, "eXIf", format!("{} bytes", c.len())),
            },
            b"tIME" if c.len() == 7 => rep.add(
                Kind::Date,
                "tIME",
                format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", be16(c, 0), c[2], c[3], c[4], c[5], c[6]),
            ),
            t if t == b"IHDR" || t == b"IDAT" || t == b"IEND" || PNG_KEEP.contains(&t) => {}
            t if t[0].is_ascii_lowercase() => {
                rep.add(Kind::Other, format!("chunk {}", String::from_utf8_lossy(t)), format!("{} bytes", c.len()))
            }
            _ => {}
        }
    }
    if end < d.len() {
        rep.add(Kind::Hidden, "Data after end of image", format!("{} bytes", d.len() - end));
    }
    Ok(())
}

fn add_png_text(rep: &mut Report, key: &str, val: &str) {
    let lk = key.to_ascii_lowercase();
    if lk == "parameters" || lk == "prompt" || lk == "workflow" {
        rep.add(Kind::Other, format!("AI generation data ({key})"), val);
    } else {
        rep.add(text_kind(key), key, val);
    }
}

/// (profile name, decompressed profile) of an iCCP chunk.
fn png_iccp(c: &[u8]) -> (String, Vec<u8>) {
    let mut it = c.splitn(2, |b| *b == 0);
    let name = String::from_utf8_lossy(it.next().unwrap_or_default()).into_owned();
    let rest = it.next().unwrap_or_default();
    let profile = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(rest.get(1..).unwrap_or_default(), 16 << 20).unwrap_or_default();
    (name, profile)
}

fn neutral_icc_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    matches!(l.as_str(), "icc" | "icc profile" | "embedded profile" | "") || STANDARD_ICC.iter().any(|s| l.contains(s))
}

/// iCCP chunk with a neutral name and a scrubbed profile, or `None` to keep it as is.
fn png_iccp_clean(c: &[u8]) -> Option<Vec<u8>> {
    let (name, mut profile) = png_iccp(c);
    let scrubbed = !profile.is_empty() && icc_scrub(&mut profile);
    if neutral_icc_name(&name) && !scrubbed {
        return None;
    }
    let mut data = b"ICC  ".to_vec();
    if scrubbed {
        data.extend(miniz_oxide::deflate::compress_to_vec_zlib(&profile, 9));
    } else {
        let at = c.iter().position(|b| *b == 0)? + 2;
        data.extend_from_slice(c.get(at..)?);
    }
    let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
    chunk.extend_from_slice(b"iCCP");
    chunk.extend_from_slice(&data);
    let crc = crc32(&chunk[4..]);
    chunk.extend_from_slice(&crc.to_be_bytes());
    Some(chunk)
}

pub(crate) fn png_clean(d: &[u8]) -> Result<Vec<u8>> {
    let (chunks, _) = png_walk(d)?;
    let mut out = Vec::with_capacity(d.len());
    out.extend_from_slice(PNG_SIG);
    for (t, r, whole) in chunks {
        let critical = t[0].is_ascii_uppercase();
        if &t == b"iCCP" {
            if let Some(c) = png_iccp_clean(&d[r]) {
                out.extend_from_slice(&c);
                continue;
            }
        }
        if critical || PNG_KEEP.contains(&&t) {
            out.extend_from_slice(&d[whole]);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- WebP

const WEBP_KEEP: &[&[u8; 4]] = &[b"VP8 ", b"VP8L", b"VP8X", b"ALPH", b"ANIM", b"ANMF", b"ICCP"];

fn webp_walk(d: &[u8]) -> Result<Vec<([u8; 4], Range<usize>, Range<usize>)>> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WEBP" {
        return malformed("not a WebP");
    }
    let riff_end = (8 + le32(d, 4)).min(d.len());
    let mut v = Vec::new();
    let mut p = 12;
    while p + 8 <= riff_end {
        let t: [u8; 4] = d[p..p + 4].try_into().unwrap();
        let len = le32(d, p + 4);
        let data_end = p + 8 + len;
        if data_end > d.len() {
            return malformed("truncated WebP chunk");
        }
        let end = (data_end + (len & 1)).min(d.len());
        v.push((t, p + 8..data_end, p..end));
        p = end;
    }
    Ok(v)
}

pub(crate) fn webp_inspect(d: &[u8], rep: &mut Report) -> Result<()> {
    for (t, r, _) in webp_walk(d)? {
        let c = &d[r];
        match &t {
            b"EXIF" => {
                let tiff = c.strip_prefix(b"Exif\0\0").unwrap_or(c);
                match exifx::parse_tiff(tiff) {
                    Some(e) => exifx::add_exif(rep, &e),
                    None => rep.add(Kind::Other, "EXIF", format!("{} bytes", c.len())),
                }
            }
            b"XMP " => xmp::add_xmp(rep, c),
            b"ICCP" => {
                if let Some(n) = personal_icc(c) {
                    rep.add(Kind::Other, "ICC profile name", n);
                }
            }
            t if WEBP_KEEP.contains(&t) => {}
            t => rep.add(Kind::Other, format!("chunk {}", String::from_utf8_lossy(t)), format!("{} bytes", c.len())),
        }
    }
    Ok(())
}

pub(crate) fn webp_clean(d: &[u8]) -> Result<Vec<u8>> {
    let chunks = webp_walk(d)?;
    let mut out = Vec::with_capacity(d.len());
    out.extend_from_slice(b"RIFF\0\0\0\0WEBP");
    for (t, _, whole) in chunks {
        if !WEBP_KEEP.contains(&&t) {
            continue;
        }
        let start = out.len();
        out.extend_from_slice(&d[whole]);
        if &t == b"ICCP" && out.len() > start + 8 {
            let end = (start + 8 + le32(&out, start + 4)).min(out.len());
            icc_scrub(&mut out[start + 8..end]);
        }
        if &t == b"VP8X" && out.len() > start + 8 {
            out[start + 8] &= !(0x08 | 0x04); // clear EXIF and XMP flags
        }
    }
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(out)
}

// ---------------------------------------------------------------- GIF

enum GifBlock {
    Keep(Range<usize>),
    Comment(Range<usize>),
    App(String, Range<usize>),
}

fn gif_subblocks(d: &[u8], mut q: usize) -> Result<usize> {
    loop {
        let Some(&n) = d.get(q) else { return malformed("truncated GIF") };
        q += 1;
        if n == 0 {
            return Ok(q);
        }
        q += n as usize;
    }
}

fn gif_walk(d: &[u8]) -> Result<(Vec<GifBlock>, usize)> {
    if d.len() < 13 || !(d.starts_with(b"GIF87a") || d.starts_with(b"GIF89a")) {
        return malformed("not a GIF");
    }
    let flags = d[10];
    let gct = if flags & 0x80 != 0 { 3 << ((flags & 7) + 1) } else { 0 };
    let mut p = 13 + gct;
    let mut v = vec![GifBlock::Keep(0..p)];
    loop {
        let Some(&b) = d.get(p) else { return malformed("truncated GIF") };
        match b {
            0x3B => {
                v.push(GifBlock::Keep(p..p + 1));
                return Ok((v, p + 1));
            }
            0x2C => {
                if p + 10 > d.len() {
                    return malformed("truncated GIF image");
                }
                let f = d[p + 9];
                let lct = if f & 0x80 != 0 { 3 << ((f & 7) + 1) } else { 0 };
                let end = gif_subblocks(d, p + 10 + lct + 1)?;
                v.push(GifBlock::Keep(p..end));
                p = end;
            }
            0x21 => {
                let label = *d.get(p + 1).unwrap_or(&0);
                let end = gif_subblocks(d, p + 2)?;
                match label {
                    0xFE => v.push(GifBlock::Comment(p..end)),
                    0xFF => {
                        let id = d.get(p + 3..p + 14).map(|x| String::from_utf8_lossy(x).into_owned()).unwrap_or_default();
                        v.push(GifBlock::App(id, p..end));
                    }
                    _ => v.push(GifBlock::Keep(p..end)),
                }
                p = end;
            }
            _ => return malformed("bad GIF block"),
        }
    }
}

const GIF_KEEP_APPS: &[&str] = &["NETSCAPE2.0", "ANIMEXTS1.0", "ICCRGBG1012"];

pub(crate) fn gif_inspect(d: &[u8], rep: &mut Report) -> Result<()> {
    let (blocks, end) = gif_walk(d)?;
    for b in blocks {
        match b {
            GifBlock::Comment(r) => {
                let mut text = String::new();
                let mut q = r.start + 2;
                while let Some(&n) = d.get(q) {
                    if n == 0 {
                        break;
                    }
                    text.push_str(&String::from_utf8_lossy(&d[q + 1..(q + 1 + n as usize).min(d.len())]));
                    q += 1 + n as usize;
                }
                rep.add(Kind::Other, "Comment", text);
            }
            GifBlock::App(id, r) if id == "XMP DataXMP" => xmp::add_xmp(rep, &d[r]),
            GifBlock::App(id, r) if !GIF_KEEP_APPS.contains(&id.as_str()) => {
                rep.add(Kind::Other, format!("Application data {}", id.trim()), format!("{} bytes", r.len()))
            }
            _ => {}
        }
    }
    if end < d.len() {
        rep.add(Kind::Hidden, "Data after end of image", format!("{} bytes", d.len() - end));
    }
    Ok(())
}

pub(crate) fn gif_clean(d: &[u8]) -> Result<Vec<u8>> {
    let (blocks, _) = gif_walk(d)?;
    let mut out = Vec::with_capacity(d.len());
    for b in blocks {
        match b {
            GifBlock::Keep(r) => out.extend_from_slice(&d[r]),
            GifBlock::App(id, r) if GIF_KEEP_APPS.contains(&id.as_str()) => out.extend_from_slice(&d[r]),
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal ICC profile whose only tag is a `desc` with the given name.
    fn profile(name: &str) -> Vec<u8> {
        let mut p = vec![0u8; 144];
        p[36..40].copy_from_slice(b"acsp");
        p[84..100].fill(7); // profile ID
        p[128..132].copy_from_slice(&1u32.to_be_bytes());
        let mut tag = b"desc\0\0\0\0".to_vec();
        tag.extend_from_slice(&(name.len() as u32 + 1).to_be_bytes());
        tag.extend_from_slice(name.as_bytes());
        tag.push(0);
        tag.extend_from_slice(&[0; 79]);
        p[132..136].copy_from_slice(b"desc");
        p[136..140].copy_from_slice(&144u32.to_be_bytes());
        p[140..144].copy_from_slice(&(tag.len() as u32).to_be_bytes());
        p.extend(tag);
        let n = p.len() as u32;
        p[0..4].copy_from_slice(&n.to_be_bytes());
        p
    }

    fn has(d: &[u8], s: &str) -> bool {
        d.windows(s.len()).any(|w| w == s.as_bytes())
    }

    fn png_chunk(t: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut c = (data.len() as u32).to_be_bytes().to_vec();
        c.extend_from_slice(t);
        c.extend_from_slice(data);
        let crc = crc32(&c[4..]);
        c.extend_from_slice(&crc.to_be_bytes());
        c
    }

    #[test]
    fn personal_colour_profile_names_are_emptied() {
        let icc = profile("SECRET's monitor");
        // JPEG with the profile split across two APP2 segments.
        let mut jpeg = vec![0xFF, 0xD8];
        let (a, b) = icc.split_at(100);
        for (i, part) in [a, b].iter().enumerate() {
            jpeg.extend_from_slice(&[0xFF, 0xE2]);
            jpeg.extend_from_slice(&((part.len() + 16) as u16).to_be_bytes());
            jpeg.extend_from_slice(b"ICC_PROFILE\0");
            jpeg.extend_from_slice(&[i as u8 + 1, 2]);
            jpeg.extend_from_slice(part);
        }
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        assert!(!crate::inspect(&jpeg).unwrap().is_clean());
        let out = crate::clean(&jpeg).unwrap();
        assert_eq!(out.len(), jpeg.len(), "profile kept, same size");
        assert!(!has(&out, "SECRET"));
        assert!(crate::inspect(&out).unwrap().is_clean());

        // PNG: profile name and description, plus a named suggested palette.
        let mut iccp = b"SECRET screen\0\0".to_vec();
        iccp.extend(miniz_oxide::deflate::compress_to_vec_zlib(&icc, 6));
        let ihdr = [0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0];
        let png = [PNG_SIG.to_vec(), png_chunk(b"IHDR", &ihdr), png_chunk(b"iCCP", &iccp), png_chunk(b"sPLT", b"SECRET palette\0\x08\x01\x02\x03\xff\0\x01"), png_chunk(b"IEND", b"")].concat();
        let before = crate::inspect(&png).unwrap();
        assert_eq!(before.findings.len(), 3, "{:#?}", before.findings);
        let out = crate::clean(&png).unwrap();
        assert!(!has(&out, "SECRET") && has(&out, "iCCP"));
        let (name, p) = png_iccp(&png_walk(&out).unwrap().0[1].1.clone().map(|i| out[i]).collect::<Vec<_>>());
        assert_eq!(name, "ICC");
        assert!(!has(&p, "SECRET") && p.len() == icc.len());
        assert!(crate::inspect(&out).unwrap().is_clean());
    }

    #[test]
    fn standard_profiles_are_left_alone() {
        for n in ["sRGB IEC61966-2.1", "Display P3", "Adobe RGB (1998)"] {
            let mut p = profile(n);
            assert!(personal_icc(&p).is_none(), "{n}");
            assert!(!icc_scrub(&mut p));
        }
    }
}
