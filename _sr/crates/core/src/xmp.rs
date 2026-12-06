//! Very small XMP reader: finds the fields that identify people, places and devices.
use crate::report::{Gps, Kind, Report};

const FIELDS: &[(&str, Kind)] = &[
    ("exif:GPSLatitude", Kind::Location),
    ("exif:GPSLongitude", Kind::Location),
    ("exif:GPSAltitude", Kind::Location),
    ("photoshop:City", Kind::Location),
    ("photoshop:State", Kind::Location),
    ("photoshop:Country", Kind::Location),
    ("Iptc4xmpCore:Location", Kind::Location),
    ("Iptc4xmpCore:CountryCode", Kind::Location),
    ("dc:creator", Kind::Person),
    ("dc:rights", Kind::Person),
    ("xmpRights:Owner", Kind::Person),
    ("photoshop:AuthorsPosition", Kind::Person),
    ("photoshop:Credit", Kind::Person),
    ("Iptc4xmpCore:CreatorContactInfo", Kind::Person),
    ("pdf:Author", Kind::Person),
    ("tiff:Make", Kind::Device),
    ("tiff:Model", Kind::Device),
    ("aux:SerialNumber", Kind::Device),
    ("aux:Lens", Kind::Device),
    ("exifEX:BodySerialNumber", Kind::Device),
    ("xmp:CreateDate", Kind::Date),
    ("xmp:ModifyDate", Kind::Date),
    ("xmp:MetadataDate", Kind::Date),
    ("photoshop:DateCreated", Kind::Date),
    ("exif:DateTimeOriginal", Kind::Date),
    ("xmp:CreatorTool", Kind::Software),
    ("pdf:Producer", Kind::Software),
    ("xmpMM:DocumentID", Kind::Software),
    ("xmpMM:InstanceID", Kind::Software),
    ("xmpMM:OriginalDocumentID", Kind::Software),
    ("xmpMM:History", Kind::Software),
    ("xmpMM:DerivedFrom", Kind::Software),
    ("dc:title", Kind::Other),
    ("dc:description", Kind::Other),
    ("dc:subject", Kind::Other),
    ("photoshop:Instructions", Kind::Other),
];

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find_value(xml: &str, name: &str) -> Option<String> {
    let attr = format!("{name}=\"");
    if let Some(i) = xml.find(&attr) {
        let rest = &xml[i + attr.len()..];
        return rest.find('"').map(|j| rest[..j].to_string());
    }
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let i = xml.find(&open)?;
    let rest = &xml[i + open.len()..];
    let gt = rest.find('>')?;
    if rest[..gt].ends_with('/') {
        return Some(strip_tags(&rest[..gt]));
    }
    let body = &rest[gt + 1..];
    let end = body.find(&close)?;
    Some(strip_tags(&body[..end]))
}

/// "2,54.006S" or "2.9001S" style coordinates.
fn parse_coord(s: &str) -> Option<f64> {
    let s = s.trim();
    let dir = s.chars().last()?;
    let num = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let mut parts = num.split(',');
    let d: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next().map(|x| x.parse().unwrap_or(0.0)).unwrap_or(0.0);
    let sec: f64 = parts.next().map(|x| x.parse().unwrap_or(0.0)).unwrap_or(0.0);
    let v = d + m / 60.0 + sec / 3600.0;
    Some(if matches!(dir, 'S' | 'W') { -v } else { v })
}

pub(crate) fn add_xmp(rep: &mut Report, data: &[u8]) {
    let xml = String::from_utf8_lossy(data);
    let mut any = false;
    for (name, kind) in FIELDS {
        if let Some(v) = find_value(&xml, name) {
            any = true;
            rep.add(*kind, *name, v);
        }
    }
    if rep.gps.is_none() {
        if let (Some(a), Some(b)) = (find_value(&xml, "exif:GPSLatitude"), find_value(&xml, "exif:GPSLongitude")) {
            if let (Some(lat), Some(lon)) = (parse_coord(&a), parse_coord(&b)) {
                rep.gps = Some(Gps { lat, lon });
            }
        }
    }
    if !any {
        rep.add(Kind::Other, "XMP", format!("{} bytes", data.len()));
    }
}
