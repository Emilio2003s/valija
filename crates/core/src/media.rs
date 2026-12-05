//! MP4 / MOV / M4A (ISO base media) and MP3.
//!
//! MP4 metadata boxes are overwritten in place with `free` boxes of the same size, so
//! every offset into the media data stays valid and nothing is re-encoded.
use crate::report::{malformed, Error, Gps, Kind, Report, Result};
use crate::xmp;

const XMP_UUID: [u8; 16] = [
    0xBE, 0x7A, 0xCF, 0xCB, 0x97, 0xA9, 0x42, 0xE8, 0x9C, 0x71, 0x99, 0x94, 0x91, 0xE3, 0xAF, 0xAC,
];
/// Timed-metadata sample formats known to carry GPS/telemetry.
const TELEMETRY: &[&[u8; 4]] = &[b"gpmd", b"camm", b"djmd", b"dbgi", b"mett"];

#[derive(Clone, Copy, Debug)]
struct Bx {
    t: [u8; 4],
    start: usize,
    body: usize,
    end: usize,
}

fn be16(d: &[u8], p: usize) -> usize {
    u16::from_be_bytes([d[p], d[p + 1]]) as usize
}
fn be32(d: &[u8], p: usize) -> usize {
    u32::from_be_bytes(d[p..p + 4].try_into().unwrap()) as usize
}
fn be64(d: &[u8], p: usize) -> u64 {
    u64::from_be_bytes(d[p..p + 8].try_into().unwrap())
}

fn boxes(d: &[u8], start: usize, end: usize) -> Result<Vec<Bx>> {
    let mut v = Vec::new();
    let mut p = start;
    while p + 8 <= end {
        let size32 = be32(d, p);
        let t: [u8; 4] = d[p + 4..p + 8].try_into().unwrap();
        let (size, hdr) = match size32 {
            1 => {
                if p + 16 > end {
                    return malformed("truncated box");
                }
                (be64(d, p + 8) as usize, 16)
            }
            0 => (end - p, 8),
            n => (n, 8),
        };
        let hdr = if &t == b"uuid" { hdr + 16 } else { hdr };
        if size < hdr || p + size > end {
            return malformed("bad box size");
        }
        v.push(Bx { t, start: p, body: p + hdr, end: p + size });
        p += size;
    }
    Ok(v)
}

fn child(d: &[u8], b: &Bx, t: &[u8; 4]) -> Option<Bx> {
    boxes(d, b.body, b.end).ok()?.into_iter().find(|c| &c.t == t)
}

/// `heic`, `avif`, `mp4`, `mov`, `m4a`... from the `ftyp` brand.
pub(crate) fn brand(d: &[u8]) -> &'static str {
    if d.len() >= 12 && &d[4..8] == b"ftyp" {
        let size = be32(d, 0).min(d.len());
        let mut brands = vec![&d[8..12]];
        if size > 16 {
            brands.extend(d[16..size].chunks(4).filter(|c| c.len() == 4));
        }
        for b in &brands {
            match *b {
                b"heic" | b"heix" | b"heim" | b"heis" | b"hevc" | b"mif1" | b"msf1" => return "heic",
                b"avif" | b"avis" => return "avif",
                _ => {}
            }
        }
        match &d[8..12] {
            b"qt  " => "mov",
            b"M4A " | b"M4B " => "m4a",
            b"3gp4" | b"3gp5" | b"3gp6" | b"3g2a" => "3gp",
            _ => "mp4",
        }
    } else {
        "mov"
    }
}

fn mac_date(secs: u64) -> Option<String> {
    // seconds since 1904-01-01
    let unix = secs as i64 - 2_082_844_800;
    if secs == 0 || unix < 0 {
        return None;
    }
    let days = unix.div_euclid(86_400);
    let rem = unix.rem_euclid(86_400);
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dd = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    Some(format!("{y:04}-{m:02}-{dd:02} {:02}:{:02}:{:02} UTC", rem / 3600, rem % 3600 / 60, rem % 60))
}

fn iso6709(s: &str) -> Option<Gps> {
    let s = s.trim().trim_end_matches('/');
    let idx: Vec<usize> = s.char_indices().filter(|(_, c)| *c == '+' || *c == '-').map(|(i, _)| i).collect();
    if idx.len() < 2 {
        return None;
    }
    let lat: f64 = s[idx[0]..idx[1]].parse().ok()?;
    let lon_end = idx.get(2).copied().unwrap_or(s.len());
    let lon: f64 = s[idx[1]..lon_end].parse().ok()?;
    Some(Gps { lat, lon })
}

fn kind_for(name: &str) -> Kind {
    let n = name.to_ascii_lowercase();
    if n.contains("location") || n.contains("xyz") || n.contains("gps") || n == "loci" {
        Kind::Location
    } else if n.contains("software") || n.contains("swr") || n.contains("too") || n.contains("encoder") {
        Kind::Software
    } else if n.contains("make") || n.contains("model") || n.contains("mak") || n.contains("mod") || n.contains("serial") || n.contains("came") || n.contains("firm") || n.contains("lens") {
        Kind::Device
    } else if n.contains("date") || n.contains("day") || n.contains("time") {
        Kind::Date
    } else if n.contains("software") || n.contains("swr") || n.contains("too") || n.contains("encoder") {
        Kind::Software
    } else if n.contains("art") || n.contains("aut") || n.contains("author") || n.contains("artist") || n.contains("owner") {
        Kind::Person
    } else {
        Kind::Other
    }
}

fn add_value(rep: &mut Report, field: String, value: String) {
    let kind = kind_for(&field);
    if kind == Kind::Location && rep.gps.is_none() {
        rep.gps = iso6709(&value);
    }
    rep.add(kind, field, value);
}

fn fourcc(t: &[u8]) -> String {
    t.iter().map(|b| if *b == 0xA9 { '©' } else { *b as char }).collect()
}

fn data_value(d: &[u8], b: &Bx) -> String {
    // 'data' box: type(4) locale(4) value
    if let Some(data) = child(d, b, b"data") {
        if data.body + 8 <= data.end {
            let ty = be32(d, data.body) & 0xFFFFFF;
            let v = &d[data.body + 8..data.end];
            return match ty {
                1 => String::from_utf8_lossy(v).into_owned(),
                2 => {
                    let u: Vec<u16> = v.chunks(2).map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
                    String::from_utf16_lossy(&u)
                }
                13 | 14 | 27 => "embedded image".into(),
                _ => format!("{} bytes", v.len()),
            };
        }
    }
    String::new()
}

fn inspect_meta(d: &[u8], m: &Bx, rep: &mut Report) {
    // 'meta' is a FullBox in ISO files but a plain box in QuickTime.
    let start = if m.body + 4 <= m.end && be32(d, m.body) == 0 { m.body + 4 } else { m.body };
    let Ok(kids) = boxes(d, start, m.end) else {
        rep.add(Kind::Other, "meta", format!("{} bytes", m.end - m.start));
        return;
    };
    let mut keys: Vec<String> = Vec::new();
    if let Some(k) = kids.iter().find(|b| &b.t == b"keys") {
        if k.body + 8 <= k.end {
            let n = be32(d, k.body + 4);
            let mut p = k.body + 8;
            for _ in 0..n {
                if p + 8 > k.end {
                    break;
                }
                let sz = be32(d, p);
                if sz < 8 || p + sz > k.end {
                    break;
                }
                keys.push(String::from_utf8_lossy(&d[p + 8..p + sz]).into_owned());
                p += sz;
            }
        }
    }
    if let Some(ilst) = kids.iter().find(|b| &b.t == b"ilst") {
        for item in boxes(d, ilst.body, ilst.end).unwrap_or_default() {
            let idx = u32::from_be_bytes(item.t) as usize;
            let name = if idx >= 1 && idx <= keys.len() { keys[idx - 1].clone() } else { fourcc(&item.t) };
            add_value(rep, name, data_value(d, &item));
        }
    }
    for k in &kids {
        if &k.t == b"xml " || &k.t == b"XMP_" {
            xmp::add_xmp(rep, &d[k.body..k.end]);
        }
    }
}

fn inspect_udta(d: &[u8], u: &Bx, rep: &mut Report) {
    let Ok(kids) = boxes(d, u.body, u.end) else {
        rep.add(Kind::Other, "udta", format!("{} bytes", u.end - u.start));
        return;
    };
    for k in kids {
        let name = fourcc(&k.t);
        match &k.t {
            b"meta" => inspect_meta(d, &k, rep),
            b"XMP_" => xmp::add_xmp(rep, &d[k.body..k.end]),
            [0xA9, ..] => {
                // QuickTime text: len(2) lang(2) text, or iTunes style with a 'data' child.
                let v = if k.body + 4 <= k.end && be16(d, k.body) + 4 <= k.end - k.body {
                    let len = be16(d, k.body);
                    String::from_utf8_lossy(&d[k.body + 4..k.body + 4 + len]).into_owned()
                } else {
                    data_value(d, &k)
                };
                add_value(rep, name, v);
            }
            b"loci" => {
                // 3GPP location: version/flags(4) lang(2) name\0 role(1) lon lat alt (16.16 fixed)
                let raw = &d[k.body..k.end];
                let mut v = format!("{} bytes", raw.len());
                if raw.len() > 6 {
                    if let Some(z) = raw[6..].iter().position(|b| *b == 0) {
                        let p = 6 + z + 2;
                        if p + 8 <= raw.len() {
                            let fx = |q: usize| i32::from_be_bytes(raw[q..q + 4].try_into().unwrap()) as f64 / 65536.0;
                            let (lon, lat) = (fx(p), fx(p + 4));
                            v = format!("{lat:.5}, {lon:.5}");
                            if rep.gps.is_none() && (lat != 0.0 || lon != 0.0) {
                                rep.gps = Some(Gps { lat, lon });
                            }
                        }
                    }
                }
                rep.add(Kind::Location, "loci", v);
            }
            _ => {
                let raw = &d[k.body..k.end];
                let printable = raw.iter().filter(|b| b.is_ascii_graphic() || **b == b' ').count();
                let v = if !raw.is_empty() && printable * 10 >= raw.len() * 9 {
                    String::from_utf8_lossy(raw).into_owned()
                } else {
                    format!("{} bytes", raw.len())
                };
                add_value(rep, name, v);
            }
        }
    }
}

/// Sample format of a track (e.g. `avc1`, `mp4a`, `gpmd`) and its sample table.
fn track_format(d: &[u8], trak: &Bx) -> Option<([u8; 4], Bx)> {
    let mdia = child(d, trak, b"mdia")?;
    let minf = child(d, &mdia, b"minf")?;
    let stbl = child(d, &minf, b"stbl")?;
    let stsd = child(d, &stbl, b"stsd")?;
    if stsd.body + 16 > stsd.end {
        return None;
    }
    let fmt: [u8; 4] = d[stsd.body + 12..stsd.body + 16].try_into().ok()?;
    Some((fmt, stbl))
}

pub(crate) fn inspect(d: &[u8], rep: &mut Report) -> Result<()> {
    if brand(d) == "heic" || brand(d) == "avif" {
        return Err(Error::Unsupported);
    }
    for b in boxes(d, 0, d.len())? {
        match &b.t {
            b"moov" => {
                for c in boxes(d, b.body, b.end)? {
                    match &c.t {
                        b"mvhd" if c.body + 12 <= c.end => {
                            let t = if d[c.body] == 1 { be64(d, c.body + 4) } else { be32(d, c.body + 4) as u64 };
                            if let Some(s) = mac_date(t) {
                                rep.add(Kind::Date, "Creation date", s);
                            }
                        }
                        b"udta" => inspect_udta(d, &c, rep),
                        b"meta" => inspect_meta(d, &c, rep),
                        b"trak" => {
                            if let Some(u) = child(d, &c, b"udta") {
                                inspect_udta(d, &u, rep);
                            }
                            if let Some(m) = child(d, &c, b"meta") {
                                inspect_meta(d, &m, rep);
                            }
                            if let Some((fmt, _)) = track_format(d, &c) {
                                if TELEMETRY.contains(&&fmt) {
                                    rep.add(Kind::Location, format!("Telemetry track ({})", fourcc(&fmt)), "GPS and sensor data recorded with the video");
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            b"udta" => inspect_udta(d, &b, rep),
            b"meta" => inspect_meta(d, &b, rep),
            b"uuid" => {
                let id = &d[b.start + 8..b.start + 24];
                if id == XMP_UUID {
                    xmp::add_xmp(rep, &d[b.body..b.end]);
                } else {
                    rep.add(Kind::Other, "uuid box", format!("{} bytes", b.end - b.start));
                }
            }
            b"PICT" | b"pnot" => rep.add(Kind::Hidden, "Preview image", "QuickTime preview"),
            _ => {}
        }
    }
    Ok(())
}

fn neutralize(out: &mut [u8], b: &Bx) {
    out[b.start + 4..b.start + 8].copy_from_slice(b"free");
    let body = if &b.t == b"uuid" { b.body - 16 } else { b.body };
    out[body..b.end].fill(0);
}

fn zero_times(out: &mut [u8], b: &Bx) {
    if b.body + 4 > b.end {
        return;
    }
    let n = if out[b.body] == 1 { 16 } else { 8 };
    if b.body + 4 + n <= b.end {
        out[b.body + 4..b.body + 4 + n].fill(0);
    }
}

/// Overwrites with zeros every sample of a telemetry track (GPS etc.).
fn zero_samples(out: &mut [u8], stbl: &Bx) -> Result<()> {
    let d = out.to_vec();
    let get = |t: &[u8; 4]| child(&d, stbl, t);
    let stsz = get(b"stsz").ok_or_else(|| Error::Refused("telemetry track without sample sizes".into()))?;
    let stsc = get(b"stsc").ok_or_else(|| Error::Refused("telemetry track without chunk map".into()))?;
    let (offsets, wide) = match (get(b"stco"), get(b"co64")) {
        (Some(b), _) => (b, false),
        (_, Some(b)) => (b, true),
        _ => return Err(Error::Refused("telemetry track without chunk offsets".into())),
    };
    let bad = || Error::Refused("telemetry track with an unexpected layout".into());
    let fixed = be32(&d, stsz.body + 4);
    let count = be32(&d, stsz.body + 8);
    let size_of = |i: usize| -> Result<usize> {
        if fixed != 0 {
            Ok(fixed)
        } else {
            let p = stsz.body + 12 + 4 * i;
            if p + 4 > stsz.end { Err(bad()) } else { Ok(be32(&d, p)) }
        }
    };
    let n_chunks = be32(&d, offsets.body + 4);
    let n_stsc = be32(&d, stsc.body + 4);
    let stsc_entry = |i: usize| -> Result<(usize, usize)> {
        let p = stsc.body + 8 + 12 * i;
        if p + 12 > stsc.end { Err(bad()) } else { Ok((be32(&d, p), be32(&d, p + 4))) }
    };
    let mut sample = 0usize;
    for chunk in 1..=n_chunks {
        let p = offsets.body + 8 + if wide { 8 } else { 4 } * (chunk - 1);
        if p + if wide { 8 } else { 4 } > offsets.end {
            return Err(bad());
        }
        let mut off = if wide { be64(&d, p) as usize } else { be32(&d, p) };
        // samples per chunk: last stsc entry whose first_chunk <= chunk
        let mut per = 0;
        for i in 0..n_stsc {
            let (first, spc) = stsc_entry(i)?;
            if first <= chunk {
                per = spc;
            } else {
                break;
            }
        }
        for _ in 0..per {
            if sample >= count {
                break;
            }
            let sz = size_of(sample)?;
            if off + sz > out.len() {
                return Err(bad());
            }
            out[off..off + sz].fill(0);
            off += sz;
            sample += 1;
        }
    }
    Ok(())
}

pub(crate) fn clean(d: &[u8]) -> Result<Vec<u8>> {
    if brand(d) == "heic" || brand(d) == "avif" {
        return Err(Error::Unsupported);
    }
    let mut out = d.to_vec();
    for b in boxes(d, 0, d.len())? {
        match &b.t {
            b"moov" => {
                for c in boxes(d, b.body, b.end)? {
                    match &c.t {
                        b"mvhd" => zero_times(&mut out, &c),
                        b"udta" | b"meta" => neutralize(&mut out, &c),
                        b"trak" => {
                            for t in boxes(d, c.body, c.end)? {
                                match &t.t {
                                    b"tkhd" => zero_times(&mut out, &t),
                                    b"udta" | b"meta" => neutralize(&mut out, &t),
                                    b"mdia" => {
                                        if let Some(h) = child(d, &t, b"mdhd") {
                                            zero_times(&mut out, &h);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            if let Some((fmt, stbl)) = track_format(d, &c) {
                                if TELEMETRY.contains(&&fmt) {
                                    zero_samples(&mut out, &stbl)?;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            b"udta" | b"meta" | b"uuid" | b"PICT" | b"pnot" => neutralize(&mut out, &b),
            _ => {}
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------ MP3

fn syncsafe(b: &[u8]) -> usize {
    ((b[0] as usize & 0x7f) << 21) | ((b[1] as usize & 0x7f) << 14) | ((b[2] as usize & 0x7f) << 7) | (b[3] as usize & 0x7f)
}

/// Returns (audio start, audio end) without ID3v2 / ID3v1 / APEv2 tags.
fn mp3_bounds(d: &[u8]) -> (usize, usize) {
    let mut start = 0;
    while d.len() >= start + 10 && &d[start..start + 3] == b"ID3" {
        let footer = if d[start + 5] & 0x10 != 0 { 10 } else { 0 };
        start = (start + 10 + syncsafe(&d[start + 6..start + 10]) + footer).min(d.len());
    }
    let mut end = d.len();
    if end >= start + 128 && &d[end - 128..end - 125] == b"TAG" {
        end -= 128;
    }
    if end >= start + 32 && &d[end - 32..end - 24] == b"APETAGEX" {
        let size = u32::from_le_bytes(d[end - 20..end - 16].try_into().unwrap()) as usize;
        let has_header = d[end - 9] & 0x80 != 0;
        end = end.saturating_sub(size + if has_header { 32 } else { 0 }).max(start);
    }
    (start, end)
}

pub(crate) fn mp3_inspect(d: &[u8], rep: &mut Report) -> Result<()> {
    if d.len() >= 10 && &d[..3] == b"ID3" {
        let ver = d[3];
        let size = syncsafe(&d[6..10]);
        let mut p = 10;
        let end = (10 + size).min(d.len());
        while p + 10 <= end && ver >= 3 {
            let id = String::from_utf8_lossy(&d[p..p + 4]).into_owned();
            if !id.chars().all(|c| c.is_ascii_alphanumeric()) {
                break;
            }
            let sz = if ver == 4 { syncsafe(&d[p + 4..p + 8]) } else { be32(d, p + 4) };
            let body = &d[(p + 10).min(end)..(p + 10 + sz).min(end)];
            let v = if id.starts_with('T') && !body.is_empty() {
                let enc = body[0];
                let t = &body[1..];
                if enc == 1 || enc == 2 {
                    let u: Vec<u16> = t.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
                    String::from_utf16_lossy(&u).trim_start_matches('\u{feff}').to_string()
                } else {
                    String::from_utf8_lossy(t).into_owned()
                }
            } else {
                format!("{} bytes", body.len())
            };
            let kind = match id.as_str() {
                "TPE1" | "TPE2" | "TCOM" | "TEXT" | "TENC" | "TOWN" | "TCOP" => Kind::Person,
                "TDRC" | "TYER" | "TDAT" | "TDEN" | "TDTG" => Kind::Date,
                "TSSE" => Kind::Software,
                "APIC" => Kind::Hidden,
                _ => Kind::Other,
            };
            rep.add(kind, format!("ID3 {id}"), v);
            p += 10 + sz;
        }
        if ver < 3 {
            rep.add(Kind::Other, "ID3v2", format!("{size} bytes"));
        }
    }
    let (s, e) = mp3_bounds(d);
    if s == 0 && e < d.len() {
        rep.add(Kind::Other, "ID3v1 / APE tag", format!("{} bytes", d.len() - e));
    }
    Ok(())
}

pub(crate) fn mp3_clean(d: &[u8]) -> Result<Vec<u8>> {
    let (s, e) = mp3_bounds(d);
    Ok(d[s..e].to_vec())
}
