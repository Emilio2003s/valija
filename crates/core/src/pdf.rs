//! PDF: removes the document information dictionary, XMP, annotation authors,
//! attachments and every previous version kept by incremental saves.
use crate::report::{Error, Kind, Report, Result};
use crate::xmp;
use lopdf::{Dictionary, Document, Object, ObjectId};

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
        let (dict, content) = match obj {
            Object::Dictionary(dct) => (dct, None),
            Object::Stream(s) => (&s.dict, Some(s)),
            _ => continue,
        };
        let ty = dict_type(dict);
        if ty == b"Metadata" {
            if let Some(s) = content {
                let bytes = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
                xmp::add_xmp(rep, &bytes);
            }
        }
        if dict.has(b"PieceInfo") {
            rep.add(Kind::Software, "PieceInfo", "private data of the editing application");
        }
        if ty == b"Annot" || dict.has(b"Subtype") && dict.has(b"Rect") {
            if let Ok(t) = dict.get(b"T") {
                rep.add(Kind::Person, "Annotation author", text(&doc, t));
            }
            if let Ok(m) = dict.get(b"M") {
                rep.add(Kind::Date, "Annotation date", text(&doc, m));
            }
            if dict_subtype(dict) == b"FileAttachment" {
                rep.add(Kind::Hidden, "Attached file", "file attached to an annotation");
            }
        }
        if Some(*id) == names {
            if dict.has(b"EmbeddedFiles") {
                rep.add(Kind::Hidden, "Attached files", "files embedded in the document");
            }
            if dict.has(b"JavaScript") {
                rep.add(Kind::Other, "JavaScript", "scripts that run when the document is opened");
            }
        }
        if ty == b"Filespec" {
            if let Ok(f) = dict.get(b"UF").or_else(|_| dict.get(b"F")) {
                rep.add(Kind::Hidden, "Attached file", text(&doc, f));
            }
        }
    }
    Ok(())
}

pub(crate) fn clean(d: &[u8]) -> Result<Vec<u8>> {
    let mut doc = load(d)?;
    doc.trailer.remove(b"Info");
    doc.trailer.remove(b"ID");
    let names = names_id(&doc);
    let cat = catalog_id(&doc);
    for (id, obj) in doc.objects.iter_mut() {
        let dict = match obj {
            Object::Dictionary(dct) => dct,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        dict.remove(b"Metadata");
        dict.remove(b"PieceInfo");
        dict.remove(b"LastModified");
        let is_annot = dict_type(dict) == b"Annot" || dict.has(b"Subtype") && dict.has(b"Rect");
        if is_annot {
            dict.remove(b"T");
            dict.remove(b"M");
            dict.remove(b"CreationDate");
            if dict_subtype(dict) == b"FileAttachment" {
                dict.remove(b"FS");
            }
        }
        if Some(*id) == names {
            dict.remove(b"EmbeddedFiles");
            dict.remove(b"JavaScript");
        }
        if Some(*id) == cat {
            dict.remove(b"AF");
            if let Ok(Object::Dictionary(n)) = dict.get_mut(b"Names") {
                n.remove(b"EmbeddedFiles");
                n.remove(b"JavaScript");
            }
        }
    }
    doc.prune_objects();
    doc.renumber_objects();
    let mut out = Vec::with_capacity(d.len());
    doc.save_to(&mut out).map_err(|e| Error::Malformed(e.to_string()))?;
    Ok(out)
}
