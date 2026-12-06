//! Turns EXIF data into findings.
use crate::report::{Gps, Kind, Report};
use exif::{Context, Exif, In, Tag, Value};

pub(crate) fn parse_tiff(tiff: &[u8]) -> Option<Exif> {
    exif::Reader::new().read_raw(tiff.to_vec()).ok()
}

/// EXIF orientation (1..=8) stored in a TIFF block, if any.
pub(crate) fn orientation(tiff: &[u8]) -> Option<u32> {
    let exif = parse_tiff(tiff)?;
    let o = exif.get_field(Tag::Orientation, In::PRIMARY)?.value.get_uint(0)?;
    (1..=8).contains(&o).then_some(o)
}

fn rational_deg(v: &Value) -> Option<f64> {
    if let Value::Rational(r) = v {
        let d = r.first()?.to_f64();
        let m = r.get(1).map(|x| x.to_f64()).unwrap_or(0.0);
        let s = r.get(2).map(|x| x.to_f64()).unwrap_or(0.0);
        let x = d + m / 60.0 + s / 3600.0;
        x.is_finite().then_some(x)
    } else {
        None
    }
}

fn gps_of(exif: &Exif) -> Option<Gps> {
    let lat = rational_deg(&exif.get_field(Tag::GPSLatitude, In::PRIMARY)?.value)?;
    let lon = rational_deg(&exif.get_field(Tag::GPSLongitude, In::PRIMARY)?.value)?;
    let r = |t| {
        exif.get_field(t, In::PRIMARY)
            .map(|f| f.display_value().to_string().to_uppercase())
            .unwrap_or_default()
    };
    let lat = if r(Tag::GPSLatitudeRef).contains('S') { -lat } else { lat };
    let lon = if r(Tag::GPSLongitudeRef).contains('W') { -lon } else { lon };
    if lat == 0.0 && lon == 0.0 {
        return None;
    }
    Some(Gps { lat, lon })
}

/// Adds every identifying EXIF field to the report.
pub(crate) fn add_exif(rep: &mut Report, exif: &Exif) {
    let mut others = 0usize;
    let mut thumbnail = false;
    for f in exif.fields() {
        if f.ifd_num == In::THUMBNAIL {
            thumbnail = true;
            continue;
        }
        if f.tag == Tag::Orientation {
            continue; // kept on purpose: needed to display the photo upright
        }
        let name = f.tag.to_string();
        let kind = if f.tag.context() == Context::Gps {
            if f.tag == Tag::GPSVersionID {
                None
            } else {
                Some(Kind::Location)
            }
        } else {
            match f.tag {
                Tag::Make | Tag::Model | Tag::LensMake | Tag::LensModel | Tag::BodySerialNumber
                | Tag::LensSerialNumber | Tag::ImageUniqueID | Tag::LensSpecification => Some(Kind::Device),
                Tag::Artist | Tag::Copyright | Tag::CameraOwnerName => Some(Kind::Person),
                Tag::DateTime | Tag::DateTimeOriginal | Tag::DateTimeDigitized | Tag::OffsetTime
                | Tag::OffsetTimeOriginal | Tag::OffsetTimeDigitized | Tag::SubSecTime
                | Tag::SubSecTimeOriginal | Tag::SubSecTimeDigitized => Some(Kind::Date),
                Tag::Software => Some(Kind::Software),
                Tag::ImageDescription | Tag::UserComment => Some(Kind::Other),
                Tag::MakerNote => {
                    rep.add(Kind::Device, "MakerNote", format!("{} bytes", value_len(&f.value)));
                    None
                }
                _ => {
                    // Windows "XP" tags: XPTitle, XPComment, XPAuthor, XPKeywords, XPSubject (UCS-2).
                    let n = f.tag.number();
                    if n == 0x013c {
                        rep.add(Kind::Software, "HostComputer", f.display_value().to_string().trim_matches('"'));
                    } else if (0x9c9b..=0x9c9f).contains(&n) {
                        if let Value::Byte(b) = &f.value {
                            let u: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
                            let kind = if n == 0x9c9d { Kind::Person } else { Kind::Other };
                            rep.add(kind, format!("XP-{n:04x}"), String::from_utf16_lossy(&u));
                        }
                    } else {
                        others += 1;
                    }
                    None
                }
            }
        };
        if let Some(kind) = kind {
            let v = match &f.value {
                Value::Ascii(parts) => parts.iter().map(|p| String::from_utf8_lossy(p).into_owned()).collect::<Vec<_>>().join(", "),
                _ => f.display_value().with_unit(exif).to_string().trim_matches('"').to_string(),
            };
            rep.add(kind, name, v);
        }
    }
    if thumbnail {
        rep.add(Kind::Hidden, "EXIF thumbnail", "embedded preview image");
    }
    if others > 0 {
        rep.add(Kind::Other, "EXIF", format!("{others} technical fields"));
    }
    if rep.gps.is_none() {
        rep.gps = gps_of(exif);
    }
}

fn value_len(v: &Value) -> usize {
    match v {
        Value::Undefined(b, _) | Value::Byte(b) => b.len(),
        _ => 0,
    }
}

/// Minimal EXIF (TIFF big-endian) block with only the Orientation tag, so cleaned
/// photos keep displaying upright.
pub(crate) fn minimal_orientation_tiff(orientation: u32) -> Vec<u8> {
    let mut t = Vec::with_capacity(26);
    t.extend_from_slice(b"MM\0\x2a\0\0\0\x08"); // header, IFD0 at 8
    t.extend_from_slice(&1u16.to_be_bytes()); // 1 entry
    t.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
    t.extend_from_slice(&3u16.to_be_bytes()); // SHORT
    t.extend_from_slice(&1u32.to_be_bytes()); // count
    t.extend_from_slice(&(orientation as u16).to_be_bytes());
    t.extend_from_slice(&[0, 0]);
    t.extend_from_slice(&0u32.to_be_bytes()); // no next IFD
    t
}
