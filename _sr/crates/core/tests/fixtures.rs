//! Runs the cleaner over every file in tests/fixtures (see scripts/make-fixtures.py).
use sinrastro_core::{clean, clean_verified, detect, inspect, Error, Kind};
use std::path::PathBuf;

fn fixtures() -> Vec<(String, Vec<u8>)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let mut v: Vec<_> = std::fs::read_dir(&dir)
        .expect("tests/fixtures missing: run scripts/make-fixtures.py")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap()))
        .filter(|(n, _)| !n.starts_with('.'))
        .collect();
    v.sort();
    assert!(v.len() >= 13, "expected the full corpus");
    v
}

#[test]
fn every_fixture_is_detected_and_reveals_something() {
    for (name, data) in fixtures() {
        assert!(detect(&data).is_some(), "{name} not detected");
        let r = inspect(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!r.is_clean(), "{name}: nothing found before cleaning");
    }
}

#[test]
fn cleaning_removes_everything() {
    for (name, data) in fixtures() {
        let (before, out, after) = clean_verified(&data).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(after.is_clean(), "{name}: still reveals {:#?}", after.findings);
        assert!(after.gps.is_none(), "{name}: location still present");
        assert!(!before.findings.is_empty());
        assert!(!out.is_empty());
    }
}

#[test]
fn location_is_found_where_planted() {
    for (name, data) in fixtures() {
        let r = inspect(&data).unwrap();
        let planted = ["photo.jpg", "screenshot.png", "image.webp", "letter.docx", "letter.odt", "video.mov"];
        if planted.contains(&name.as_str()) {
            let g = r.gps.unwrap_or_else(|| panic!("{name}: GPS not decoded"));
            assert!((g.lat + 2.897).abs() < 0.01 && (g.lon + 79.004).abs() < 0.01, "{name}: {g:?}");
            assert!(r.findings.iter().any(|f| f.kind == Kind::Location));
        }
    }
}

#[test]
fn cleaning_is_idempotent() {
    for (name, data) in fixtures() {
        let once = clean(&data).unwrap();
        let twice = clean(&once).unwrap();
        assert_eq!(once, twice, "{name}: second pass changed the file");
    }
}

#[test]
fn image_pixels_are_untouched() {
    for (name, data) in fixtures() {
        let fmt = match name.rsplit('.').next().unwrap() {
            "jpg" => image::ImageFormat::Jpeg,
            "png" => image::ImageFormat::Png,
            "webp" => image::ImageFormat::WebP,
            "gif" => image::ImageFormat::Gif,
            _ => continue,
        };
        let a = image::load_from_memory_with_format(&data, fmt).unwrap().to_rgba8();
        let b = image::load_from_memory_with_format(&clean(&data).unwrap(), fmt).unwrap().to_rgba8();
        assert_eq!(a.dimensions(), b.dimensions(), "{name}");
        assert!(a.as_raw() == b.as_raw(), "{name}: pixels differ");
    }
}

#[test]
fn jpeg_keeps_orientation_and_drops_trailer() {
    let (_, data) = fixtures().into_iter().find(|(n, _)| n == "photo.jpg").unwrap();
    let out = clean(&data).unwrap();
    assert!(out.ends_with(&[0xFF, 0xD9]), "data after EOI must be removed");
    let exif = exif::Reader::new().read_from_container(&mut std::io::Cursor::new(&out)).unwrap();
    let o = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY).unwrap();
    assert_eq!(o.value.get_uint(0), Some(6));
    assert_eq!(exif.fields().count(), 1, "only Orientation may remain");
}

#[test]
fn video_keeps_its_size_and_media() {
    for (name, data) in fixtures() {
        if name.ends_with(".mp4") || name.ends_with(".mov") || name.ends_with(".m4a") {
            let out = clean(&data).unwrap();
            assert_eq!(out.len(), data.len(), "{name}: offsets must not move");
        }
    }
}

#[test]
fn pdf_drops_previous_versions() {
    let (_, data) = fixtures().into_iter().find(|(n, _)| n == "document.pdf").unwrap();
    assert!(data.windows(5).filter(|w| w == b"%%EOF").count() > 1);
    let out = clean(&data).unwrap();
    assert_eq!(out.windows(5).filter(|w| w == b"%%EOF").count(), 1);
}

#[test]
fn garbage_and_truncated_input_never_panics() {
    assert_eq!(inspect(b"hello world").unwrap_err(), Error::Unsupported);
    assert_eq!(clean(&[]).unwrap_err(), Error::Unsupported);
    for (name, data) in fixtures() {
        for cut in [5usize, 12, 40, 100, data.len() / 3, data.len() / 2, data.len().saturating_sub(7)] {
            let part = &data[..cut.min(data.len())];
            let r = std::panic::catch_unwind(|| {
                let _ = inspect(part);
                let _ = clean(part);
            });
            assert!(r.is_ok(), "{name} truncated at {cut} panicked");
        }
        // flip bytes in the middle
        let mut bad = data.clone();
        for i in (0..bad.len()).step_by(97) {
            bad[i] ^= 0x5A;
        }
        let r = std::panic::catch_unwind(|| {
            let _ = inspect(&bad);
            let _ = clean(&bad);
        });
        assert!(r.is_ok(), "{name} corrupted panicked");
    }
}
