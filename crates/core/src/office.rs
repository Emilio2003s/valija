//! Office documents (DOCX, XLSX, PPTX) and OpenDocument (ODT, ODS, ODP).
//! Removes document properties, comment and revision authors, edit-session IDs,
//! template and file paths, printer names, zip timestamps, and cleans embedded photos.
use crate::report::{Error, Kind, Report, Result};
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;
use quick_xml::{Reader, Writer};
use std::collections::{HashMap, HashSet};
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

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";
const META_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:meta:1.0";
const LOEXT_NS: &str = "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0";
const TEXT_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";

fn local(q: &str) -> &str {
    match q.rfind(':') {
        Some(i) => &q[i + 1..],
        None => q,
    }
}

fn ns_of(r: ResolveResult) -> String {
    match r {
        ResolveResult::Bound(n) => n.as_ref().to_string(),
        _ => String::new(),
    }
}

/// Paths on the author's computer or network (C:\Users\..., \\server\share, file://, /Users/...).
fn local_path(v: &str) -> bool {
    let l = v.to_ascii_lowercase();
    let b = v.as_bytes();
    l.starts_with("file:")
        || v.starts_with("\\\\")
        || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/'))
        || l.starts_with('/')
        || ["/users/", "\\users\\", "/home/", "\\documents and settings\\"].iter().any(|p| l.contains(p))
}

/// Attributes removed entirely.
fn drop_attr(ns: &str, q: &str) -> bool {
    let l = local(q);
    l.starts_with("rsid") || l == "textId" || (ns == W_NS && l == "date") || l == "dateUtc" || l == "dT"
}

/// Attributes whose value identifies a person; the value is emptied.
fn blank_attr(path: &str, elem: &str, q: &str) -> Option<Kind> {
    let l = local(q);
    let el = local(elem);
    match l {
        "author" | "initials" | "userId" | "providerId" | "userName" => Some(Kind::Person),
        "name" if el == "cmAuthor" || el == "userInfo" || el == "author" && path.starts_with("ppt/") => Some(Kind::Person),
        "displayName" if el == "person" => Some(Kind::Person),
        "url" if el == "absPath" => Some(Kind::Software),
        _ => None,
    }
}

/// Elements removed with everything inside.
fn skip_element(e: &BytesStart, ctx: &Ctx) -> Option<(Kind, String, String)> {
    let q = e.name();
    let l = local(q.as_ref());
    let attr = |n: &str| e.attributes().flatten().find(|a| local(a.key.as_ref()) == n).map(|a| a.value.to_string());
    match l {
        "rsids" => return Some((Kind::Software, "w:rsids".into(), "edit-session identifiers".into())),
        "docId" => return Some((Kind::Software, "Document ID".into(), attr("val").unwrap_or_default())),
        "docVars" => return Some((Kind::Other, "Document variables".into(), "values stored by macros and add-ins".into())),
        "config-item" => {
            if let Some(v) = attr("name") {
                if v == "PrinterName" || v == "PrinterSetup" {
                    return Some((Kind::Device, format!("settings {v}"), "printer information".into()));
                }
            }
        }
        // Links to parts that are removed (macros, shared-workbook history).
        "Relationship" if ctx.path.ends_with(".rels") => {
            let target = attr("Target").unwrap_or_default();
            if attr("TargetMode").as_deref() != Some("External") && ctx.removed.contains(&resolve_target(ctx.path, &target)) {
                return Some((Kind::Hidden, "Relationship".into(), String::new()));
            }
        }
        "Override" if ctx.path == "[content_types].xml" => {
            let part = attr("PartName").unwrap_or_default();
            if ctx.removed.contains(&part.trim_start_matches('/').to_ascii_lowercase()) {
                return Some((Kind::Hidden, "Override".into(), String::new()));
            }
        }
        _ => {}
    }
    None
}

/// Elements whose text is a person's name, a date or deleted text. Matched by namespace,
/// so `<purl:creator xmlns:purl="http://purl.org/dc/elements/1.1/">` is caught too.
fn blank_text(ns: &str, q: &str) -> Option<(Kind, String)> {
    let l = local(q);
    match (ns, l) {
        (DC_NS, "creator") => Some((Kind::Person, "dc:creator".into())),
        (DC_NS, "date") => Some((Kind::Date, "dc:date".into())),
        (META_NS, "creator-initials") => Some((Kind::Person, "meta:creator-initials".into())),
        (LOEXT_NS, "sender-initials") => Some((Kind::Person, "loext:sender-initials".into())),
        (W_NS, "delText" | "delInstrText") | (TEXT_NS, "deletion") => Some((Kind::Hidden, "Deleted text (tracked changes)".into())),
        _ if q == "author" => Some((Kind::Person, "author".into())),
        _ => None,
    }
}

struct Ctx<'a> {
    /// Lower-case part name.
    path: &'a str,
    /// Lower-case names of parts removed from the package.
    removed: &'a HashSet<String>,
    /// customXml data store: every text is emptied.
    blank_all: bool,
}

fn rewrite_start(ctx: &Ctx, e: &BytesStart, r: &NsReader<&[u8]>, rep: &mut Report, rsids: &mut usize) -> BytesStart<'static> {
    let name = e.name();
    let mut ne = BytesStart::new(name.as_ref().to_string());
    let attrs: Vec<_> = e.attributes().with_checks(false).flatten().collect();
    let external = attrs.iter().any(|a| a.key.as_ref() == "TargetMode" && a.value.as_ref() == "External");
    for a in attrs {
        let k = a.key.as_ref();
        let ns = ns_of(r.resolver().resolve_attribute(a.key).0);
        if drop_attr(&ns, k) {
            if local(k).starts_with("rsid") || local(k) == "textId" {
                *rsids += 1;
            } else {
                rep.add(Kind::Date, format!("{} date", local(name.as_ref())), a.value.as_ref());
            }
            continue;
        }
        if let Some(kind) = blank_attr(ctx.path, name.as_ref(), k) {
            rep.add(kind, k, a.value.as_ref());
            ne.push_attribute((k, ""));
            continue;
        }
        let link = (external && k == "Target") || local(k) == "href";
        if link && local_path(&a.value) {
            rep.add(Kind::Software, "File path", a.value.as_ref());
            ne.push_attribute((k, ""));
            continue;
        }
        ne.push_attribute(a);
    }
    ne
}

fn scrub_xml(ctx: &Ctx, xml: &[u8], rep: &mut Report) -> Result<Vec<u8>> {
    let mut r = NsReader::from_reader(xml);
    r.config_mut().trim_text(false);
    r.config_mut().check_end_names = false;
    let mut w = Writer::new(Vec::with_capacity(xml.len()));
    let mut skip = 0usize;
    let mut blank: Vec<(usize, Kind, String)> = Vec::new();
    let mut depth = 0usize;
    let mut rsids = 0usize;
    let path = ctx.path;
    let err = |e: quick_xml::Error| Error::Malformed(format!("{path}: {e}"));
    let werr = |e: std::io::Error| Error::Malformed(e.to_string());
    loop {
        let ev = r.read_event().map_err(err)?;
        match ev {
            Event::Eof => break,
            Event::Start(e) => {
                depth += 1;
                if skip > 0 {
                    skip += 1;
                    report_skipped(&e, rep);
                    continue;
                }
                if let Some((k, f, v)) = skip_element(&e, ctx) {
                    rep.add(k, f, v);
                    skip = 1;
                    continue;
                }
                let ne = rewrite_start(ctx, &e, &r, rep, &mut rsids);
                let ns = ns_of(r.resolver().resolve_element(e.name()).0);
                if let Some((k, f)) = blank_text(&ns, e.name().as_ref()) {
                    blank.push((depth, k, f));
                } else if ctx.blank_all {
                    blank.push((depth, Kind::Other, format!("customXml {}", local(e.name().as_ref()))));
                }
                w.write_event(Event::Start(ne)).map_err(werr)?;
            }
            Event::Empty(e) => {
                if skip > 0 {
                    report_skipped(&e, rep);
                    continue;
                }
                if let Some((k, f, v)) = skip_element(&e, ctx) {
                    rep.add(k, f, v);
                    continue;
                }
                let ne = rewrite_start(ctx, &e, &r, rep, &mut rsids);
                w.write_event(Event::Empty(ne)).map_err(werr)?;
            }
            Event::End(e) => {
                if skip > 0 {
                    skip -= 1;
                    depth -= 1;
                    continue;
                }
                if matches!(blank.last(), Some((d, _, _)) if *d == depth) {
                    blank.pop();
                }
                depth = depth.saturating_sub(1);
                w.write_event(Event::End(e)).map_err(werr)?;
            }
            Event::Text(t) => {
                if skip > 0 {
                    continue;
                }
                if let Some((_, k, f)) = blank.last() {
                    rep.add(*k, f.clone(), t.to_string());
                    continue;
                }
                w.write_event(Event::Text(t)).map_err(werr)?;
            }
            Event::CData(t) if !blank.is_empty() => {
                if skip == 0 {
                    let (_, k, f) = blank.last().unwrap();
                    rep.add(*k, f.clone(), t.into_inner());
                }
            }
            Event::GeneralRef(t) => {
                if skip > 0 || !blank.is_empty() {
                    continue;
                }
                w.write_event(Event::GeneralRef(t)).map_err(werr)?;
            }
            other => {
                if skip == 0 {
                    w.write_event(other).map_err(werr)?;
                }
            }
        }
    }
    if rsids > 0 {
        rep.add(Kind::Software, "Edit-session IDs (rsid)", format!("{rsids} identifiers that link documents edited on the same computer"));
    }
    Ok(w.into_inner())
}

/// Names and values of document variables inside a removed `w:docVars`.
fn report_skipped(e: &BytesStart, rep: &mut Report) {
    if local(e.name().as_ref()) == "docVar" {
        let get = |n: &str| e.attributes().flatten().find(|a| local(a.key.as_ref()) == n).map(|a| a.value.to_string()).unwrap_or_default();
        rep.add(Kind::Other, format!("docVar {}", get("name")), get("val"));
    }
}

/// Absolute, lower-case part name a relationship in `rels` points to.
fn resolve_target(rels: &str, target: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if !target.starts_with('/') {
        // a/b/_rels/c.xml.rels -> a/b/
        let dir = rels.rsplit_once("_rels/").map(|(d, _)| d).unwrap_or("");
        parts.extend(dir.split('/').filter(|s| !s.is_empty()));
    }
    for seg in target.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/").to_ascii_lowercase()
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

/// `role` is `core`, `app`, `custom` or `meta`.
fn minimal_part(role: &str, original: &[u8]) -> Option<Vec<u8>> {
    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    let x = match role {
        "core" => format!(r#"{HEAD}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"></cp:coreProperties>"#),
        "app" => format!(r#"{HEAD}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"></Properties>"#),
        "custom" => format!(r#"{HEAD}<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"></Properties>"#),
        "meta" => {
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

/// Lower-case part name -> role (`core`, `app`, `custom`, `meta`) of the property parts,
/// at their usual place and wherever the package relationships say they are.
fn property_parts(entries: &[Entry]) -> HashMap<String, &'static str> {
    let mut m: HashMap<String, &'static str> = [
        ("docprops/core.xml", "core"),
        ("docprops/app.xml", "app"),
        ("docprops/custom.xml", "custom"),
        ("meta.xml", "meta"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let Some(rels) = entries.iter().find(|e| e.name.eq_ignore_ascii_case("_rels/.rels")) else { return m };
    let mut r = Reader::from_reader(rels.data.as_slice());
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let get = |n: &str| e.attributes().flatten().find(|a| a.key.as_ref() == n).map(|a| a.value.to_string());
                let (Some(ty), Some(target)) = (get("Type"), get("Target")) else { continue };
                let role = if ty.ends_with("/metadata/core-properties") {
                    "core"
                } else if ty.ends_with("/extended-properties") {
                    "app"
                } else if ty.ends_with("/custom-properties") {
                    "custom"
                } else {
                    continue;
                };
                m.insert(resolve_target("_rels/.rels", &target), role);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    m
}

/// Parts removed from the package, with the reason shown to the user.
fn removed_part(lname: &str) -> Option<(Kind, &'static str, &'static str)> {
    let file = lname.rsplit('/').next().unwrap_or(lname);
    if file == "vbaproject.bin" || file == "vbadata.xml" {
        return Some((Kind::Hidden, "Macros (VBA project)", "macros, which can contain names and file paths; removed"));
    }
    if lname.starts_with("xl/revisions/") {
        return Some((Kind::Hidden, "Shared-workbook change history", "previous cell values and who changed them"));
    }
    None
}

/// customXml data stores, except bibliography and cover-page data whose text is
/// shown in the document itself.
fn is_custom_store(lname: &str, data: &[u8]) -> bool {
    let Some(f) = lname.strip_prefix("customxml/") else { return false };
    if !(f.starts_with("item") && !f.starts_with("itemprops") && f.ends_with(".xml")) {
        return false;
    }
    let head = String::from_utf8_lossy(&data[..data.len().min(2048)]);
    !(head.contains("officeDocument/2006/bibliography") || head.contains("office/2006/coverPageProps"))
}

/// Windows DEVMODE saved by Office: printer name (UTF-16, first 64 bytes) and the
/// driver's private data. Both are zeroed; paper size and orientation stay.
fn scrub_printer(data: &[u8], rep: &mut Report) -> Vec<u8> {
    let mut out = data.to_vec();
    let n = out.len().min(64);
    let u: Vec<u16> = out[..n].chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).take_while(|c| *c != 0).collect();
    rep.add(Kind::Device, "Printer", String::from_utf16_lossy(&u));
    out[..n].fill(0);
    let size = if out.len() >= 72 { u16::from_le_bytes([out[68], out[69]]) as usize } else { 0 };
    let start = if (72..=out.len()).contains(&size) { size } else { n };
    if out[start..].iter().any(|b| *b != 0) {
        rep.add(Kind::Device, "Printer driver data", format!("{} bytes", out.len() - start));
    }
    out[start..].fill(0);
    out
}

/// Images in formats we cannot clean: reported so the result is never called clean.
fn opaque_image(d: &[u8]) -> Option<&'static str> {
    if d.starts_with(b"II*\0") || d.starts_with(b"MM\0*") || d.starts_with(b"II+\0") || d.starts_with(b"MM\0+") {
        return Some("TIFF image");
    }
    if d.len() >= 12 && &d[4..8] == b"ftyp" && matches!(crate::media::brand(d), "heic" | "avif") {
        return Some("HEIC/AVIF image");
    }
    if d.starts_with(b"\0\0\0\x0cjP  ") || d.starts_with(&[0xFF, 0x4F, 0xFF, 0x51]) {
        return Some("JPEG 2000 image");
    }
    if d.starts_with(b"8BPS") {
        return Some("Photoshop image");
    }
    None
}

fn is_xml(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".xml") || n.ends_with(".rels") || n.ends_with(".vml")
}

/// Documents embedded in documents are processed recursively; deeper nesting is refused
/// so a crafted file cannot exhaust the stack.
const MAX_NESTING: usize = 3;

thread_local! {
    static NESTING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct NestGuard;

impl NestGuard {
    fn enter() -> Result<NestGuard> {
        let n = NESTING.with(|c| c.get());
        if n >= MAX_NESTING {
            return Err(Error::Refused("documents nested too deeply inside each other".into()));
        }
        NESTING.with(|c| c.set(n + 1));
        Ok(NestGuard)
    }
}

impl Drop for NestGuard {
    fn drop(&mut self) {
        NESTING.with(|c| c.set(c.get() - 1));
    }
}

/// Processes all entries. With `write`, returns the cleaned zip.
fn process(d: &[u8], rep: &mut Report, write: bool) -> Result<Option<Vec<u8>>> {
    let _nest = NestGuard::enter()?;
    let entries = read_zip(d)?;
    let odf = entries.iter().any(|e| e.name == "mimetype");
    let props = property_parts(&entries);
    let mut removed: HashSet<String> = HashSet::new();
    for e in &entries {
        let l = e.name.to_ascii_lowercase();
        if let Some((k, f, v)) = removed_part(&l) {
            if !e.dir {
                rep.add(k, f, v);
            }
            removed.insert(l);
        }
    }
    // Relationship files of removed parts go too.
    for e in &entries {
        let l = e.name.to_ascii_lowercase();
        if let Some((dir, file)) = l.rsplit_once("_rels/") {
            if removed.contains(&format!("{dir}{}", file.trim_end_matches(".rels"))) {
                removed.insert(l);
            }
        }
    }
    let mut zw = write.then(|| ZipWriter::new(Cursor::new(Vec::with_capacity(d.len()))));
    let mut ordered: Vec<&Entry> = entries.iter().collect();
    // ODF requires "mimetype" to be the first entry, stored.
    ordered.sort_by_key(|e| e.name != "mimetype");
    for e in ordered {
        let lname = e.name.to_ascii_lowercase();
        if removed.contains(&lname) {
            continue;
        }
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
        let data: Vec<u8> = if let Some(min) = props.get(&lname).and_then(|role| minimal_part(role, &e.data)) {
            report_properties(&lname, &e.data, rep);
            min
        } else if is_xml(&e.name) || (odf && lname.ends_with(".xml")) {
            let ctx = Ctx { path: &lname, removed: &removed, blank_all: is_custom_store(&lname, &e.data) };
            scrub_xml(&ctx, &e.data, rep)?
        } else if lname.contains("printersettings/") && lname.ends_with(".bin") {
            scrub_printer(&e.data, rep)
        } else if let Some(fmt) = crate::detect(&e.data) {
            // Photos, PDFs and documents embedded in the document. Anything that cannot be
            // inspected or cleaned is reported, so the result is never called clean.
            match crate::inspect_as(&e.data, fmt) {
                Ok(inner) => {
                    rep.merge_embedded(&e.name, inner);
                    match write.then(|| crate::clean_as(&e.data, fmt)) {
                        Some(Ok(c)) => c,
                        Some(Err(x)) => {
                            rep.add(Kind::Hidden, e.name.clone(), format!("embedded {} that could not be cleaned: {x}", fmt.name()));
                            e.data.clone()
                        }
                        None => e.data.clone(),
                    }
                }
                Err(x) => {
                    rep.add(Kind::Hidden, e.name.clone(), format!("embedded {} that cannot be inspected: {x}", fmt.name()));
                    e.data.clone()
                }
            }
        } else if let Some(what) = opaque_image(&e.data) {
            rep.add(Kind::Hidden, e.name.clone(), format!("{what}: its metadata cannot be removed; convert it to JPEG or PNG"));
            e.data.clone()
        } else {
            if lname.ends_with(".bin") && lname.contains("embeddings") {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn zip(parts: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = ZipWriter::new(Cursor::new(Vec::new()));
        for (n, d) in parts {
            z.start_file(*n, SimpleFileOptions::default()).unwrap();
            z.write_all(d).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    /// Every part of the cleaned file, decompressed, must be free of `SECRET`.
    fn assert_no_secret(out: &[u8]) {
        for e in read_zip(out).unwrap() {
            let hit = e.data.windows(6).any(|w| w == b"SECRET") || e.name.contains("SECRET");
            assert!(!hit, "{} still contains the secret: {}", e.name, String::from_utf8_lossy(&e.data));
        }
    }

    const CT: &[u8] = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/word/vbaProject.bin" ContentType="application/vnd.ms-office.vbaProject"/><Override PartName="/xl/revisions/revisionHeaders.xml" ContentType="x"/></Types>"#;

    #[test]
    fn unsupported_or_broken_images_are_never_called_clean() {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xFE, 0, 8];
        jpeg.extend_from_slice(b"SECRET");
        jpeg.extend_from_slice(b"junk"); // not a marker: cannot be parsed
        let docx = zip(&[
            ("[Content_Types].xml", CT),
            ("word/document.xml", b"<w:document/>"),
            ("word/media/a.tiff", b"II*\0\x08\0\0\0SECRET"),
            ("word/media/b.jpg", &jpeg),
        ]);
        let out = crate::clean(&docx).unwrap();
        let after = crate::inspect(&out).unwrap();
        assert!(after.findings.iter().any(|f| f.field == "word/media/a.tiff"), "{:?}", after.findings);
        assert!(after.findings.iter().any(|f| f.field == "word/media/b.jpg"), "{:?}", after.findings);
    }

    #[test]
    fn hidden_ooxml_parts_are_cleaned() {
        let docx = zip(&[
            ("[Content_Types].xml", CT),
            ("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="props/core.xml"/></Relationships>"#),
            ("props/core.xml", br#"<cp:coreProperties xmlns:cp="x" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:creator>SECRET</dc:creator><cp:lastModifiedBy>SECRET</cp:lastModifiedBy></cp:coreProperties>"#),
            ("customXml/item1.xml", br#"<p:properties xmlns:p="x"><Owner><DisplayName>SECRET</DisplayName></Owner></p:properties>"#),
            ("word/document.xml", br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="w14"><w:p w14:textId="SECRET"><w:del w:author="SECRET" w:date="2026-01-01"><w:r><w:delText>SECRET words</w:delText></w:r></w:del></w:p></w:document>"#),
            ("word/settings.xml", br#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w15="w15"><w15:docId w15:val="{SECRET}"/><w:docVars><w:docVar w:name="SECRET" w:val="SECRET"/></w:docVars></w:settings>"#),
            ("word/comments.XML", br#"<w:comments xmlns:w="x"><w:comment w:author="SECRET"/></w:comments>"#),
            ("word/_rels/document.xml.rels", br#"<Relationships><Relationship Id="a" Target="vbaProject.bin"/><Relationship Id="b" TargetMode="External" Target="C:\Users\SECRET\a.xlsx"/><Relationship Id="c" TargetMode="External" Target="\\SECRET\share\b.docx"/><Relationship Id="d" Target="styles.xml"/></Relationships>"#),
            ("word/styles.xml", b"<w:styles/>"),
            ("word/vbaProject.bin", b"SECRET macros"),
            ("word/_rels/vbaProject.bin.rels", br#"<Relationships><Relationship Id="a" Target="vbaData.xml"/></Relationships>"#),
            ("word/vbaData.xml", b"<wne:vbaSuppData>SECRET</wne:vbaSuppData>"),
            ("word/printerSettings/printerSettings1.bin", "SECRET printer".encode_utf16().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>().as_slice()),
        ]);
        let before = crate::inspect(&docx).unwrap();
        for f in ["dc:creator", "customXml DisplayName", "Deleted text (tracked changes)", "Document ID", "docVar SECRET", "Macros (VBA project)", "File path", "Printer", "w:author"] {
            assert!(before.findings.iter().any(|x| x.field == f), "{f} not reported: {:#?}", before.findings);
        }
        let out = crate::clean(&docx).unwrap();
        assert_no_secret(&out);
        let after = crate::inspect(&out).unwrap();
        assert!(after.is_clean(), "{:#?}", after.findings);
        let parts = read_zip(&out).unwrap();
        assert!(!parts.iter().any(|e| e.name.contains("vba")), "macros kept");
        let rels = parts.iter().find(|e| e.name == "word/_rels/document.xml.rels").unwrap();
        let rels = String::from_utf8_lossy(&rels.data);
        assert!(!rels.contains("vbaProject") && rels.contains("styles.xml"), "{rels}");
        let ct = String::from_utf8_lossy(&parts.iter().find(|e| e.name == "[Content_Types].xml").unwrap().data).into_owned();
        assert!(!ct.contains("vbaProject"), "{ct}");
    }

    #[test]
    fn spreadsheet_user_names_and_history_are_removed() {
        let xlsx = zip(&[
            ("[Content_Types].xml", CT),
            ("xl/workbook.xml", br#"<workbook><fileSharing readOnlyRecommended="1" userName="SECRET"/></workbook>"#),
            ("xl/usernames.xml", br#"<users><userInfo guid="{0}" name="SECRET" id="1"/></users>"#),
            ("xl/_rels/workbook.xml.rels", br#"<Relationships><Relationship Id="a" Target="revisions/revisionHeaders.xml"/><Relationship Id="b" Target="/xl/usernames.xml"/></Relationships>"#),
            ("xl/revisions/revisionHeaders.xml", br#"<headers><header userName="SECRET"/></headers>"#),
            ("xl/revisions/_rels/revisionHeaders.xml.rels", br#"<Relationships><Relationship Id="a" Target="revisionLog1.xml"/></Relationships>"#),
            ("xl/revisions/revisionLog1.xml", b"<revisions><rcc><oc><v>SECRET</v></oc></rcc></revisions>"),
            ("xl/externalLinks/_rels/externalLink1.xml.rels", br#"<Relationships><Relationship Id="a" TargetMode="External" Target="/Users/SECRET/Desktop/a.xlsx"/></Relationships>"#),
        ]);
        let out = crate::clean(&xlsx).unwrap();
        assert_no_secret(&out);
        assert!(crate::inspect(&out).unwrap().is_clean());
        let parts = read_zip(&out).unwrap();
        assert!(!parts.iter().any(|e| e.name.starts_with("xl/revisions")));
        let rels = parts.iter().find(|e| e.name == "xl/_rels/workbook.xml.rels").unwrap();
        assert!(!String::from_utf8_lossy(&rels.data).contains("revision"));
    }

    #[test]
    fn odf_names_are_matched_by_namespace() {
        let odt = zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.text"),
            ("content.xml", br#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:xlink="http://www.w3.org/1999/xlink"><text:tracked-changes><text:changed-region><text:deletion><office:change-info><dc:creator>SECRET</dc:creator></office:change-info><text:p>SECRET deleted</text:p></text:deletion></text:changed-region></text:tracked-changes><text:p>kept<office:annotation xmlns:purl="http://purl.org/dc/elements/1.1/"><purl:creator>SECRET</purl:creator><purl:date>2026</purl:date></office:annotation><text:a xlink:href="file:///home/SECRET/x.odt">link</text:a></text:p></office:document-content>"#),
        ]);
        let before = crate::inspect(&odt).unwrap();
        assert!(before.findings.iter().any(|f| f.field == "dc:creator" && f.value == "SECRET"), "{:#?}", before.findings);
        let out = crate::clean(&odt).unwrap();
        assert_no_secret(&out);
        let content = read_zip(&out).unwrap().into_iter().find(|e| e.name == "content.xml").unwrap();
        assert!(String::from_utf8_lossy(&content.data).contains("kept"));
        assert!(crate::inspect(&out).unwrap().is_clean());
    }

    #[test]
    fn deeply_nested_documents_are_refused_not_overflowed() {
        let mut doc = zip(&[("[Content_Types].xml", CT), ("word/document.xml", b"<w:document/>")]);
        for _ in 0..200 {
            doc = zip(&[("[Content_Types].xml", CT), ("word/document.xml", b"<w:document/>"), ("word/embeddings/x.docx", &doc)]);
        }
        let r = crate::inspect(&doc).unwrap();
        assert!(r.findings.iter().any(|f| f.value.contains("nested too deeply")), "{:#?}", r.findings);
        let out = crate::clean(&doc).unwrap();
        assert!(!crate::inspect(&out).unwrap().is_clean());
    }
}
