//! Office documents (DOCX, XLSX, PPTX) and OpenDocument (ODT, ODS, ODP).
//! Removes document properties, comment and revision authors, edit-session IDs,
//! template and file paths, printer names, zip timestamps, and cleans embedded photos.
use crate::report::{Error, Kind, Report, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, Writer};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

const MAX_TOTAL: u64 = 1 << 30; // zip-bomb guard: 1 GiB uncompressed

pub(crate) struct Entry {
    name: String,
    data: Vec<u8>,
    dir: bool,
}

pub(crate) fn read_zip(d: &[u8]) -> Result<Vec<Entry>> {
    let mut ar = ZipArchive::new(Cursor::new(d)).map_err(|e| Error::Malformed(e.to_string()))?;
    let mut total = 0u64;
    let mut out = Vec::with_capacity(ar.len());
    for i in 0..ar.len() {
        let mut f = ar.by_index(i).map_err(|e| match e {
            zip::result::ZipError::UnsupportedArchive(m) if m.contains("assword") => Error::Encrypted,
            e => Error::Malformed(e.to_string()),
        })?;
        if f.encrypted() {
            return Err(Error::Encrypted);
        }
        total += f.size();
        if total > MAX_TOTAL {
            return Err(Error::Refused("archive too large once uncompressed".into()));
        }
        let name = f.name().map_err(|e| Error::Malformed(e.to_string()))?.to_string();
        let dir = f.is_dir();
        let mut data = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut data).map_err(|e| Error::Malformed(e.to_string()))?;
        out.push(Entry { name, data, dir });
    }
    Ok(out)
}

/// `docx`, `xlsx`, `pptx`, `odt`, ... or `None` if this zip is not an office document.
pub(crate) fn kind_of(entries: &[Entry]) -> Option<&'static str> {
    if let Some(m) = entries.iter().find(|e| e.name == "mimetype") {
        let m = String::from_utf8_lossy(&m.data);
        let m = m.trim();
        return Some(match m {
            _ if m.ends_with("opendocument.text") => "odt",
            _ if m.ends_with("opendocument.spreadsheet") => "ods",
            _ if m.ends_with("opendocument.presentation") => "odp",
            _ if m.ends_with("opendocument.graphics") => "odg",
            _ if m.starts_with("application/vnd.oasis.opendocument") => "odf",
            _ => return None,
        });
    }
    if entries.iter().any(|e| e.name == "[Content_Types].xml") {
        let has = |p: &str| entries.iter().any(|e| e.name.starts_with(p));
        return Some(if has("word/") {
            "docx"
        } else if has("xl/") {
            "xlsx"
        } else if has("ppt/") {
            "pptx"
        } else {
            "ooxml"
        });
    }
    None
}

// ------------------------------------------------------------------ XML rules

fn local(q: &str) -> &str {
    match q.rfind(':') {
        Some(i) => &q[i + 1..],
        None => q,
    }
}

/// Attributes removed entirely.
fn drop_attr(q: &str) -> bool {
    let l = local(q);
    l.starts_with("rsid") || q == "w:date" || l == "dateUtc" || l == "dT"
}

/// Attributes whose value identifies a person; the value is emptied.
fn blank_attr(path: &str, elem: &str, q: &str) -> Option<Kind> {
    let l = local(q);
    let el = local(elem);
    match l {
        "author" | "initials" | "userId" | "providerId" => Some(Kind::Person),
        "name" if el == "cmAuthor" || el == "author" && path.starts_with("ppt/") => Some(Kind::Person),
        "displayName" if el == "person" => Some(Kind::Person),
        "url" if el == "absPath" => Some(Kind::Software),
        _ => None,
    }
}

/// Elements removed with everything inside.
fn skip_element(e: &BytesStart) -> Option<(Kind, String, String)> {
    let q = e.name();
    let l = local(q.as_ref());
    if l == "rsids" {
        return Some((Kind::Software, "w:rsids".into(), "edit-session identifiers".into()));
    }
    if l == "config-item" {
        for a in e.attributes().flatten() {
            if local(a.key.as_ref()) == "name" {
                let v = a.value.to_string();
                if v == "PrinterName" || v == "PrinterSetup" {
                    return Some((Kind::Device, format!("settings {v}"), "printer information".into()));
                }
            }
        }
    }
    None
}

/// Elements whose text is a person's name or a date.
fn blank_text(q: &str) -> Option<Kind> {
    match q {
        "dc:creator" | "meta:creator-initials" | "loext:sender-initials" | "author" => Some(Kind::Person),
        "dc:date" => Some(Kind::Date),
        _ => None,
    }
}

fn rewrite_start(path: &str, e: &BytesStart, rep: &mut Report, rsids: &mut usize) -> BytesStart<'static> {
    let name = e.name();
    let mut ne = BytesStart::new(name.as_ref().to_string());
    let attrs: Vec<_> = e.attributes().with_checks(false).flatten().collect();
    let external = attrs.iter().any(|a| a.key.as_ref() == "TargetMode" && a.value.as_ref() == "External");
    for a in attrs {
        let k = a.key.as_ref();
        if drop_attr(k) {
            if local(k).starts_with("rsid") {
                *rsids += 1;
            } else {
                rep.add(Kind::Date, format!("{} date", local(name.as_ref())), a.value.as_ref());
            }
            continue;
        }
        if let Some(kind) = blank_attr(path, name.as_ref(), k) {
            rep.add(kind, k, a.value.as_ref());
            ne.push_attribute((k, ""));
            continue;
        }
        if external && k == "Target" && a.value.starts_with("file:") {
            rep.add(Kind::Software, "File path", a.value.as_ref());
            ne.push_attribute((k, ""));
            continue;
        }
        ne.push_attribute(a);
    }
    ne
}

fn scrub_xml(path: &str, xml: &[u8], rep: &mut Report) -> Result<Vec<u8>> {
    let mut r = Reader::from_reader(xml);
    r.config_mut().trim_text(false);
    r.config_mut().check_end_names = false;
    let mut w = Writer::new(Vec::with_capacity(xml.len()));
    let mut skip = 0usize;
    let mut blank: Option<(usize, Kind, String)> = None;
    let mut depth = 0usize;
    let mut rsids = 0usize;
    let err = |e: quick_xml::Error| Error::Malformed(format!("{path}: {e}"));
    loop {
        let ev = r.read_event().map_err(err)?;
        match ev {
            Event::Eof => break,
            Event::Start(e) => {
                depth += 1;
                if skip > 0 {
                    skip += 1;
                    continue;
                }
                if let Some((k, f, v)) = skip_element(&e) {
                    rep.add(k, f, v);
                    skip = 1;
                    continue;
                }
                let ne = rewrite_start(path, &e, rep, &mut rsids);
                if let Some(k) = blank_text(e.name().as_ref()) {
                    blank = Some((depth, k, e.name().as_ref().to_string()));
                }
                w.write_event(Event::Start(ne)).map_err(|e| Error::Malformed(e.to_string()))?;
            }
            Event::Empty(e) => {
                if skip > 0 || skip_element(&e).is_some() {
                    if skip == 0 {
                        let (k, f, v) = skip_element(&e).unwrap();
                        rep.add(k, f, v);
                    }
                    continue;
                }
                let ne = rewrite_start(path, &e, rep, &mut rsids);
                w.write_event(Event::Empty(ne)).map_err(|e| Error::Malformed(e.to_string()))?;
            }
            Event::End(e) => {
                if skip > 0 {
                    skip -= 1;
                    depth -= 1;
                    continue;
                }
                if matches!(blank, Some((d, _, _)) if d == depth) {
                    blank = None;
                }
                depth = depth.saturating_sub(1);
                w.write_event(Event::End(e)).map_err(|e| Error::Malformed(e.to_string()))?;
            }
            Event::Text(t) => {
                if skip > 0 {
                    continue;
                }
                if let Some((_, k, ref f)) = blank {
                    rep.add(k, f.clone(), t.to_string());
                    continue;
                }
                w.write_event(Event::Text(t)).map_err(|e| Error::Malformed(e.to_string()))?;
            }
            Event::GeneralRef(t) => {
                if skip > 0 || blank.is_some() {
                    continue;
                }
                w.write_event(Event::GeneralRef(t)).map_err(|e| Error::Malformed(e.to_string()))?;
            }
            other => {
                if skip == 0 {
                    w.write_event(other).map_err(|e| Error::Malformed(e.to_string()))?;
                }
            }
        }
    }
    if rsids > 0 {
        rep.add(Kind::Software, "Edit-session IDs (rsid)", format!("{rsids} identifiers that link documents edited on the same computer"));
    }
    Ok(w.into_inner())
}

/// Reports every leaf text of a properties file (core.xml, app.xml, custom.xml, meta.xml).
fn report_properties(path: &str, xml: &[u8], rep: &mut Report) {
    let mut r = Reader::from_reader(xml);
    let mut stack: Vec<(String, Option<String>)> = Vec::new();
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => {
                let n = e.name().as_ref().to_string();
                let mut label = None;
                for a in e.attributes().flatten() {
                    if local(a.key.as_ref()) == "name" {
                        label = Some(a.value.to_string());
                    }
                }
                stack.push((n, label));
            }
            Ok(Event::End(_)) => {
                stack.pop();
            }
            Ok(Event::Text(t)) => {
                let Some((n, _)) = stack.last() else { continue };
                let v = t.to_string();
                if v.trim().is_empty() {
                    continue;
                }
                // custom properties: <property name="X"><vt:lpwstr>value</vt:lpwstr></property>
                let custom = stack.iter().rev().find_map(|(_, l)| l.clone());
                let l = local(n).to_string();
                let kind = match l.as_str() {
                    "creator" | "lastModifiedBy" | "initial-creator" | "Company" | "Manager" | "HyperlinkBase" => Some(Kind::Person),
                    "created" | "modified" | "lastPrinted" | "creation-date" | "date" | "print-date" => Some(Kind::Date),
                    "Application" | "AppVersion" | "generator" | "Template" | "TotalTime" | "editing-duration"
                    | "editing-cycles" | "revision" | "template" => Some(Kind::Software),
                    "title" | "subject" | "keywords" | "keyword" | "description" | "category" | "contentStatus"
                    | "identifier" | "language" => Some(Kind::Other),
                    _ if custom.is_some() => Some(Kind::Other),
                    _ => None,
                };
                if let Some(k) = kind {
                    let field = match custom {
                        Some(c) if path.contains("custom") || l == "user-defined" => format!("custom: {c}"),
                        _ => n.clone(),
                    };
                    rep.add(k, field, v);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
}

fn minimal_part(path: &str, original: &[u8]) -> Option<Vec<u8>> {
    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    let x = match path {
        "docProps/core.xml" => format!(r#"{HEAD}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"></cp:coreProperties>"#),
        "docProps/app.xml" => format!(r#"{HEAD}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"></Properties>"#),
        "docProps/custom.xml" => format!(r#"{HEAD}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"></Properties>"#),
        "meta.xml" => {
            let o = String::from_utf8_lossy(original);
            let version = o
                .find("office:version=\"")
                .and_then(|i| o[i + 16..].split('"').next().map(str::to_string))
                .unwrap_or_else(|| "1.2".into());
            format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" office:version="{version}"><office:meta/></office:document-meta>"#)
        }
        _ => return None,
    };
    Some(x.into_bytes())
}

fn is_xml(name: &str) -> bool {
    name.ends_with(".xml") || name.ends_with(".rels") || name.ends_with(".vml")
}

/// Processes all entries. With `write`, returns the cleaned zip.
fn process(d: &[u8], rep: &mut Report, write: bool) -> Result<Option<Vec<u8>>> {
    let entries = read_zip(d)?;
    let odf = entries.iter().any(|e| e.name == "mimetype");
    let mut zw = write.then(|| ZipWriter::new(Cursor::new(Vec::with_capacity(d.len()))));
    let mut ordered: Vec<&Entry> = entries.iter().collect();
    // ODF requires "mimetype" to be the first entry, stored.
    ordered.sort_by_key(|e| e.name != "mimetype");
    for e in ordered {
        let opts = SimpleFileOptions::default()
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644)
            .compression_method(if e.name == "mimetype" { CompressionMethod::Stored } else { CompressionMethod::Deflated });
        if e.dir {
            if let Some(z) = zw.as_mut() {
                z.add_directory(e.name.trim_end_matches('/'), opts).map_err(|x| Error::Malformed(x.to_string()))?;
            }
            continue;
        }
        let data: Vec<u8> = if let Some(min) = minimal_part(&e.name, &e.data) {
            report_properties(&e.name, &e.data, rep);
            min
        } else if is_xml(&e.name) || (odf && e.name.ends_with(".xml")) {
            scrub_xml(&e.name, &e.data, rep)?
        } else if let Some(fmt) = crate::detect(&e.data) {
            // Photos, PDFs and documents embedded in the document.
            let inner = crate::inspect_as(&e.data, fmt).unwrap_or_else(|_| Report::new(fmt.name()));
            let cleaned = if write { crate::clean_as(&e.data, fmt).ok() } else { None };
            rep.merge_embedded(&e.name, inner);
            cleaned.unwrap_or_else(|| e.data.clone())
        } else {
            if e.name.ends_with(".bin") && e.name.contains("embeddings") {
                rep.add(Kind::Hidden, e.name.clone(), "embedded object that cannot be inspected");
            }
            e.data.clone()
        };
        if let Some(z) = zw.as_mut() {
            z.start_file(e.name.as_str(), opts).map_err(|x| Error::Malformed(x.to_string()))?;
            z.write_all(&data).map_err(|x| Error::Malformed(x.to_string()))?;
        }
    }
    match zw {
        Some(z) => Ok(Some(z.finish().map_err(|x| Error::Malformed(x.to_string()))?.into_inner())),
        None => Ok(None),
    }
}

pub(crate) fn inspect(d: &[u8], rep: &mut Report) -> Result<()> {
    process(d, rep, false).map(|_| ())
}

pub(crate) fn clean(d: &[u8]) -> Result<Vec<u8>> {
    let mut scratch = Report::new("zip");
    Ok(process(d, &mut scratch, true)?.unwrap_or_default())
}
