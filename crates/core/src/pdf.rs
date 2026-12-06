//! PDF: removes the document information dictionary, XMP, annotation authors,
//! attachments and every previous version kept by incremental saves.
use crate::report::{Error, Kind, Report, Result};
use crate::xmp;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::BTreeSet;

fn decode(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u: Vec<u16> = bytes[2..].chunks(2).map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
        String::from_utf16_lossy(&u)
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else {
        bytes.iter().map(|b| *b as char).collect()
    }
}

fn text(doc: &Document, o: &Object) -> String {
    match o {
        Object::Reference(id) => doc.get_object(*id).map(|o| text(doc, o)).unwrap_or_default(),
        Object::String(b, _) => decode(b),
        Object::Name(n) => String::from_utf8_lossy(n).into_owned(),
        Object::Integer(i) => i.to_string(),
        Object::Real(r) => r.to_string(),
        Object::Boolean(b) => b.to_string(),
        _ => String::new(),
    }
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    match o {
        Object::Reference(id) => doc.get_object(*id).ok().and_then(|o| resolve(doc, o)),
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

fn load(d: &[u8]) -> Result<Document> {
    // Never rewrite encrypted documents: we could not guarantee the result.
    let head = &d[..d.len().min(4096)];
    let tail = &d[d.len().saturating_sub(65536)..];
    let has = |hay: &[u8]| hay.windows(8).any(|w| w == b"/Encrypt");
    if has(head) || has(tail) {
        return Err(Error::Encrypted);
    }
    let doc = Document::load_mem(d).map_err(|e| Error::Malformed(e.to_string()))?;
    if doc.is_encrypted() || doc.trailer.has(b"Encrypt") {
        return Err(Error::Encrypted);
    }
    Ok(doc)
}

fn catalog_id(doc: &Document) -> Option<ObjectId> {
    doc.trailer.get(b"Root").ok()?.as_reference().ok()
}

fn names_id(doc: &Document) -> Option<ObjectId> {
    let cat = doc.get_object(catalog_id(doc)?).ok()?.as_dict().ok()?;
    cat.get(b"Names").ok()?.as_reference().ok()
}

fn dict_type(d: &Dictionary) -> Vec<u8> {
    d.get(b"Type").and_then(|o| o.as_name()).map(|n| n.to_vec()).unwrap_or_default()
}
fn dict_subtype(d: &Dictionary) -> Vec<u8> {
    d.get(b"Subtype").and_then(|o| o.as_name()).map(|n| n.to_vec()).unwrap_or_default()
}

/// Every dictionary and array inside `o` (not following references), `o` included.
fn walk<'a>(o: &'a Object, f: &mut dyn FnMut(&'a Object)) {
    f(o);
    match o {
        Object::Dictionary(d) => d.iter().for_each(|(_, v)| walk(v, f)),
        Object::Stream(s) => s.dict.iter().for_each(|(_, v)| walk(v, f)),
        Object::Array(a) => a.iter().for_each(|v| walk(v, f)),
        _ => {}
    }
}

fn walk_mut(o: &mut Object, f: &mut dyn FnMut(&mut Object)) {
    f(o);
    match o {
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, v)| walk_mut(v, f)),
        Object::Stream(s) => s.dict.iter_mut().for_each(|(_, v)| walk_mut(v, f)),
        Object::Array(a) => a.iter_mut().for_each(|v| walk_mut(v, f)),
        _ => {}
    }
}

fn as_dict(o: &Object) -> Option<&Dictionary> {
    match o {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

fn is_annot(d: &Dictionary) -> bool {
    dict_type(d) == b"Annot" || d.has(b"Subtype") && d.has(b"Rect")
}

/// Text of a JavaScript action (string or stream).
fn js_text(doc: &Document, o: &Object) -> String {
    match o {
        Object::Reference(id) => doc.get_object(*id).map(|o| js_text(doc, o)).unwrap_or_default(),
        Object::Stream(s) => {
            let b = s.decompressed_content_with_limit(1 << 20).unwrap_or_else(|_| s.content.clone());
            decode(&b)
        }
        o => text(doc, o),
    }
}

const MAX_IMAGE: usize = 256 << 20;

/// JPEG bytes of an image stream whose last filter is DCTDecode, after undoing the
/// filters before it (e.g. ASCII85Decode). `None` for other images.
fn jpeg_of(s: &Stream) -> Option<std::result::Result<Vec<u8>, String>> {
    let filters: Vec<Vec<u8>> = s.filters().ok()?.into_iter().map(|f| f.to_vec()).collect();
    if !matches!(filters.last().map(|f| f.as_slice()), Some(b"DCTDecode" | b"DCT")) {
        return None;
    }
    if filters.len() == 1 {
        return Some(Ok(s.content.clone()));
    }
    let mut pre = s.clone();
    let prefix: Vec<Object> = filters[..filters.len() - 1].iter().map(|f| Object::Name(f.clone())).collect();
    pre.dict.set("Filter", Object::Array(prefix));
    if let Ok(Object::Array(p)) = s.dict.get(b"DecodeParms") {
        pre.dict.set("DecodeParms", Object::Array(p[..p.len().min(filters.len() - 1)].to_vec()));
    }
    Some(pre.decompressed_content_with_limit(MAX_IMAGE).map_err(|e| e.to_string()))
}

/// IDs of FileAttachment annotations and of the pop-ups that belong to them.
fn attachment_annots(doc: &Document) -> BTreeSet<ObjectId> {
    let fa: BTreeSet<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, o)| as_dict(o).is_some_and(|d| dict_subtype(d) == b"FileAttachment"))
        .map(|(id, _)| *id)
        .collect();
    let popups = doc.objects.iter().filter(|(_, o)| {
        as_dict(o).is_some_and(|d| d.get(b"Parent").and_then(|p| p.as_reference()).is_ok_and(|p| fa.contains(&p)) && dict_subtype(d) == b"Popup")
    });
    let popups: Vec<ObjectId> = popups.map(|(id, _)| *id).collect();
    fa.into_iter().chain(popups).collect()
}

pub(crate) fn inspect(d: &[u8], rep: &mut Report) -> Result<()> {
    let doc = load(d)?;
    if let Some(info) = doc.trailer.get(b"Info").ok().and_then(|o| resolve(&doc, o)) {
        for (k, v) in info.iter() {
            let key = String::from_utf8_lossy(k).into_owned();
            let kind = match key.as_str() {
                "Author" => Kind::Person,
                "Creator" | "Producer" => Kind::Software,
                "CreationDate" | "ModDate" => Kind::Date,
                _ => Kind::Other,
            };
            rep.add(kind, key, text(&doc, v));
        }
    }
    if let Ok(id) = doc.trailer.get(b"ID") {
        if let Ok(arr) = id.as_array() {
            if let Some(Object::String(b, _)) = arr.first() {
                let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
                rep.add(Kind::Software, "Document ID", hex);
            }
        }
    }
    let revisions = d.windows(5).filter(|w| w == b"%%EOF").count();
    if revisions > 1 {
        rep.add(Kind::Hidden, "Previous versions", format!("{} earlier versions saved inside the file", revisions - 1));
    }
    let names = names_id(&doc);
    for (id, obj) in &doc.objects {
        if let Object::Stream(s) = obj {
            if dict_type(&s.dict) == b"Metadata" {
                let bytes = s.decompressed_content_with_limit(MAX_IMAGE).unwrap_or_else(|_| s.content.clone());
                xmp::add_xmp(rep, &bytes);
            }
            match jpeg_of(s) {
                Some(Ok(jpeg)) => {
                    let mut inner = Report::new("jpeg");
                    match crate::image::jpeg_inspect(&jpeg, &mut inner) {
                        Ok(()) => rep.merge_embedded(&format!("Image {}", id.0), inner),
                        Err(e) => rep.add(Kind::Hidden, format!("Image {}", id.0), format!("JPEG image that cannot be inspected: {e}")),
                    }
                }
                Some(Err(e)) => rep.add(Kind::Hidden, format!("Image {}", id.0), format!("JPEG image that cannot be decoded: {e}")),
                None => {}
            }
        }
        if let Some(dict) = as_dict(obj) {
            if Some(*id) == names {
                if dict.has(b"EmbeddedFiles") {
                    rep.add(Kind::Hidden, "Attached files", "files embedded in the document");
                }
                if dict.has(b"JavaScript") {
                    rep.add(Kind::Other, "JavaScript", "scripts that run when the document is opened");
                }
            }
        }
        walk(obj, &mut |o| {
            let Some(dict) = as_dict(o) else { return };
            let ty = dict_type(dict);
            if dict.has(b"PieceInfo") {
                rep.add(Kind::Software, "PieceInfo", "private data of the editing application");
            }
            if is_annot(dict) {
                // On form fields /T is the field name, not an author.
                if dict_subtype(dict) != b"Widget" {
                    if let Ok(t) = dict.get(b"T") {
                        rep.add(Kind::Person, "Annotation author", text(&doc, t));
                    }
                }
                if let Ok(m) = dict.get(b"M") {
                    rep.add(Kind::Date, "Annotation date", text(&doc, m));
                }
                if dict_subtype(dict) == b"FileAttachment" && dict.has(b"FS") {
                    rep.add(Kind::Hidden, "Attached file", "file attached to an annotation");
                }
            }
            if dict.get(b"S").and_then(|o| o.as_name()).is_ok_and(|n| n == b"JavaScript") {
                if let Ok(js) = dict.get(b"JS") {
                    rep.add(Kind::Other, "JavaScript", js_text(&doc, js));
                }
            }
            if dict.has(b"Thumb") {
                rep.add(Kind::Hidden, "Page thumbnail", "small picture of the page, possibly of an earlier version");
            }
            if dict.has(b"AF") {
                rep.add(Kind::Hidden, "Associated files", "files attached to the document or a page");
            }
            if ty == b"Filespec" || dict.has(b"EF") {
                if let Ok(f) = dict.get(b"UF").or_else(|_| dict.get(b"F")) {
                    rep.add(Kind::Hidden, "Attached file", text(&doc, f));
                }
            }
        });
    }
    Ok(())
}

pub(crate) fn clean(d: &[u8]) -> Result<Vec<u8>> {
    let mut doc = load(d)?;
    doc.trailer.remove(b"Info");
    doc.trailer.remove(b"ID");
    let names = names_id(&doc);
    let cat = catalog_id(&doc);
    let dropped = attachment_annots(&doc);
    for (id, obj) in doc.objects.iter_mut() {
        if let Object::Stream(s) = obj {
            // JPEG photos keep their EXIF/XMP inside the image stream.
            if let Some(Ok(jpeg)) = jpeg_of(s) {
                if let Ok(clean) = crate::image::jpeg_clean_embedded(&jpeg) {
                    if clean != s.content {
                        if let Ok(Object::Array(p)) = s.dict.get(b"DecodeParms") {
                            let last = p.last().cloned().unwrap_or(Object::Null);
                            s.dict.set("DecodeParms", last);
                        }
                        s.dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
                        s.set_content(clean);
                    }
                }
            }
        }
        if Some(*id) == names {
            if let Some(dict) = match obj {
                Object::Dictionary(d) => Some(d),
                _ => None,
            } {
                dict.remove(b"EmbeddedFiles");
                dict.remove(b"JavaScript");
            }
        }
        if Some(*id) == cat {
            if let Object::Dictionary(dict) = obj {
                if let Ok(Object::Dictionary(n)) = dict.get_mut(b"Names") {
                    n.remove(b"EmbeddedFiles");
                    n.remove(b"JavaScript");
                }
            }
        }
        walk_mut(obj, &mut |o| {
            if let Object::Array(a) = o {
                // Attachment annotations (and their pop-ups) are removed from the page.
                a.retain(|x| match x {
                    Object::Reference(r) => !dropped.contains(r),
                    Object::Dictionary(d) => dict_subtype(d) != b"FileAttachment",
                    _ => true,
                });
                return;
            }
            let dict = match o {
                Object::Dictionary(dct) => dct,
                Object::Stream(s) => &mut s.dict,
                _ => return,
            };
            dict.remove(b"Metadata");
            dict.remove(b"PieceInfo");
            dict.remove(b"LastModified");
            dict.remove(b"AF");
            dict.remove(b"EF");
            dict.remove(b"Thumb");
            if is_annot(dict) {
                if dict_subtype(dict) != b"Widget" {
                    dict.remove(b"T");
                }
                dict.remove(b"M");
                dict.remove(b"CreationDate");
                if dict_subtype(dict) == b"FileAttachment" {
                    dict.remove(b"FS");
                }
            }
            if dict.get(b"S").and_then(|o| o.as_name()).is_ok_and(|n| n == b"JavaScript") && dict.has(b"JS") {
                dict.set("JS", Object::string_literal(""));
            }
        });
    }
    doc.prune_objects();
    doc.renumber_objects();
    let mut out = Vec::with_capacity(d.len());
    doc.save_to(&mut out).map_err(|e| Error::Malformed(e.to_string()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    /// Minimal PDF with the given objects (numbered from 1) and catalog `1 0 R`.
    fn pdf(objs: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offs = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(o);
            out.extend_from_slice(b"\nendobj\n");
        }
        let x = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offs {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n", objs.len() + 1).as_bytes());
        out
    }

    fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
        let mut v = format!("<< /Length {} {dict} >>\nstream\n", data.len()).into_bytes();
        v.extend_from_slice(data);
        v.extend_from_slice(b"\nendstream");
        v
    }

    fn page(extra: &str, objs: Vec<Vec<u8>>, cat: &str) -> Vec<u8> {
        let mut all = vec![
            format!("<< /Type /Catalog /Pages 2 0 R {cat} >>").into_bytes(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] {extra} >>").into_bytes(),
        ];
        all.extend(objs);
        pdf(&all)
    }

    fn has(d: &[u8], s: &str) -> bool {
        d.windows(s.len()).any(|w| w == s.as_bytes())
    }

    const PHOTO: &[u8] = include_bytes!("../../../tests/fixtures/photo.jpg");

    #[test]
    fn jpeg_images_lose_their_exif() {
        let flate = miniz_oxide::deflate::compress_to_vec_zlib(PHOTO, 6);
        let img = "/Type /XObject /Subtype /Image /Width 8 /Height 8 /ColorSpace /DeviceRGB /BitsPerComponent 8";
        let doc = page(
            "/Resources << /XObject << /A 4 0 R /B 5 0 R >> >>",
            vec![stream(&format!("{img} /Filter /DCTDecode"), PHOTO), stream(&format!("{img} /Filter [/FlateDecode /DCTDecode]"), &flate)],
            "",
        );
        let before = crate::inspect(&doc).unwrap();
        assert!(before.findings.iter().any(|f| f.field.starts_with("Image 4") && f.field.contains("Make")), "{:#?}", before.findings);
        assert!(before.findings.iter().any(|f| f.field.starts_with("Image 5")), "{:#?}", before.findings);
        let out = crate::clean(&doc).unwrap();
        let after = crate::inspect(&out).unwrap();
        assert!(after.is_clean(), "{:#?}", after.findings);
        assert!(!has(&out, "Exif") && has(&out, "JFIF"));
    }

    #[test]
    fn form_field_names_survive() {
        let doc = page(
            "/Annots [4 0 R 5 0 R]",
            vec![b"<< /Type /Annot /Subtype /Widget /FT /Tx /T (dni) /V (1) /Rect [0 0 10 10] /P 3 0 R >>".to_vec(), b"<< /Type /Annot /Subtype /Text /Rect [0 0 1 1] /T (SECRET) >>".to_vec()],
            "/AcroForm << /Fields [4 0 R] >>",
        );
        let before = crate::inspect(&doc).unwrap();
        assert!(!before.findings.iter().any(|f| f.value == "dni"), "field name reported as author");
        let out = crate::clean(&doc).unwrap();
        assert!(has(&out, "(dni)") && !has(&out, "SECRET"));
        assert!(crate::inspect(&out).unwrap().is_clean());
    }

    #[test]
    fn javascript_actions_are_neutralised() {
        let doc = page(
            "/AA << /O << /S /JavaScript /JS (app.alert\\('SECRET1'\\)) >> >>",
            vec![],
            "/OpenAction << /S /JavaScript /JS (app.launchURL\\('http://SECRET2'\\)) >>",
        );
        let before = crate::inspect(&doc).unwrap();
        assert_eq!(before.findings.iter().filter(|f| f.field == "JavaScript").count(), 2, "{:#?}", before.findings);
        let out = crate::clean(&doc).unwrap();
        assert!(!has(&out, "SECRET"));
        assert!(crate::inspect(&out).unwrap().is_clean());
    }

    #[test]
    fn attachments_are_removed_whatever_their_path() {
        // Associated file on a page, Filespec without /Type.
        let af = page(
            "/AF [4 0 R]",
            vec![b"<< /F (SECRET.txt) /UF (SECRET.txt) /EF << /F 5 0 R >> >>".to_vec(), stream("/Type /EmbeddedFile", b"SECRET data")],
            "",
        );
        assert!(!crate::inspect(&af).unwrap().is_clean());
        let out = crate::clean(&af).unwrap();
        assert!(!has(&out, "SECRET"));
        assert!(crate::inspect(&out).unwrap().is_clean());
        // File attachment annotation with a pop-up: both go, nothing is left behind.
        let fa = page(
            "/Annots [4 0 R 5 0 R]",
            vec![
                b"<< /Type /Annot /Subtype /FileAttachment /Rect [0 0 9 9] /FS 6 0 R /Popup 5 0 R >>".to_vec(),
                b"<< /Type /Annot /Subtype /Popup /Rect [0 0 9 9] /Parent 4 0 R >>".to_vec(),
                b"<< /Type /Filespec /F (SECRET.txt) /EF << /F 7 0 R >> >>".to_vec(),
                stream("/Type /EmbeddedFile", b"SECRET data"),
            ],
            "",
        );
        let out = crate::clean(&fa).unwrap();
        assert!(!has(&out, "SECRET") && !has(&out, "FileAttachment") && !has(&out, "Popup"));
        assert!(crate::inspect(&out).unwrap().is_clean());
    }
}
