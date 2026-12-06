//! Limpiar: anyone can check what a file says about them and save a clean copy, without
//! sending it anywhere. The files stay in this process; the window only gets the reports
//! (and a preview of images, to cover faces).

use std::path::{Path, PathBuf};

use base64::Engine;
use serde::Serialize;
use tauri::State;
use tauri::ipc::{InvokeBody, Request};
use valija_clean::{Report, clean_verified, inspect};

use crate::{AppState, Res, e};

/// Images larger than this get no preview (and so no face covering).
const PREVIEW_MAX: usize = 40 << 20;
/// Files larger than this are not loaded into memory.
const FILE_MAX: u64 = 2 << 30;

pub struct Item {
    id: u32,
    name: String,
    bytes: Vec<u8>,
    covered: u32,
    report: Result<Report, valija_clean::Error>,
    cleaned: Option<(Vec<u8>, Report)>,
}

#[derive(Serialize)]
pub struct View {
    id: u32,
    name: String,
    size: usize,
    report: Option<Report>,
    error: Option<valija_clean::Error>,
    /// data: URL of the image, for jpeg, png and webp (the formats faces can be covered in).
    preview: Option<String>,
    covered: u32,
    /// What is left after cleaning; present once the file is cleaned.
    after: Option<Report>,
}

fn mime(format: &str) -> Option<&'static str> {
    match format {
        "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn view(it: &Item) -> View {
    let report = it.report.as_ref().ok().cloned();
    let preview = report
        .as_ref()
        .and_then(|r| mime(r.format))
        .filter(|_| it.bytes.len() <= PREVIEW_MAX)
        .map(|m| format!("data:{m};base64,{}", base64::engine::general_purpose::STANDARD.encode(&it.bytes)));
    View {
        id: it.id,
        name: it.name.clone(),
        size: it.bytes.len(),
        report,
        error: it.report.as_ref().err().cloned(),
        preview,
        covered: it.covered,
        after: it.cleaned.as_ref().map(|(_, a)| a.clone()),
    }
}

fn new_item(st: &mut crate::CleanState, name: String, bytes: Vec<u8>) -> View {
    st.seq += 1;
    let report = inspect(&bytes);
    let it = Item { id: st.seq, name, bytes, covered: 0, report, cleaned: None };
    let v = view(&it);
    st.items.push(it);
    v
}

fn header(req: &Request<'_>, name: &str) -> Res<String> {
    let v = req.headers().get(name).and_then(|v| v.to_str().ok()).ok_or_else(|| format!("missing {name}"))?;
    // Names are sent percent-encoded, as headers only carry ASCII.
    Ok(percent_decode(v))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(n) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(n);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn body(req: &Request<'_>) -> Res<Vec<u8>> {
    match req.body() {
        InvokeBody::Raw(b) => Ok(b.clone()),
        _ => Err("expected file bytes".into()),
    }
}

/// Files chosen with the picker.
#[tauri::command]
pub async fn clean_add(paths: Vec<String>, st: State<'_, AppState>) -> Res<Vec<View>> {
    let read = tokio::task::spawn_blocking(move || -> Res<Vec<(String, Vec<u8>)>> {
        paths
            .iter()
            .map(|p| {
                let p = Path::new(p);
                let len = std::fs::metadata(p).map_err(|err| format!("{}: {err}", p.display()))?.len();
                if len > FILE_MAX {
                    return Err(format!("{}: too large", p.display()));
                }
                let bytes = std::fs::read(p).map_err(|err| format!("{}: {err}", p.display()))?;
                Ok((p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), bytes))
            })
            .collect()
    })
    .await
    .map_err(e)??;
    let mut g = st.clean.lock().await;
    Ok(read.into_iter().map(|(n, b)| new_item(&mut g, n, b)).collect())
}

/// A file dropped on the window: its bytes, with the name in the `x-name` header.
#[tauri::command]
pub async fn clean_add_bytes(request: Request<'_>, st: State<'_, AppState>) -> Res<View> {
    let name = header(&request, "x-name")?;
    let bytes = body(&request)?;
    let mut g = st.clean.lock().await;
    Ok(new_item(&mut g, name, bytes))
}

/// The image with faces covered replaces the original in the list (`x-id`, `x-covered`).
#[tauri::command]
pub async fn clean_redacted(request: Request<'_>, st: State<'_, AppState>) -> Res<View> {
    let id: u32 = header(&request, "x-id")?.parse().map_err(e)?;
    let covered: u32 = header(&request, "x-covered")?.parse().map_err(e)?;
    let bytes = body(&request)?;
    let mut g = st.clean.lock().await;
    let it = g.items.iter_mut().find(|i| i.id == id).ok_or("not found")?;
    // Covering faces re-encodes the photo, which drops most of its metadata. The list keeps
    // what the original said, plus anything new, so the person still sees what is removed.
    it.report = match (inspect(&bytes), &it.report) {
        (Ok(mut new), Ok(old)) => {
            let mut all = old.findings.clone();
            all.extend(new.findings.drain(..).filter(|f| !old.findings.contains(f)));
            new.findings = all;
            new.gps = new.gps.or(old.gps);
            Ok(new)
        }
        (r, _) => r,
    };
    it.bytes = bytes;
    it.covered = covered;
    it.cleaned = None;
    Ok(view(it))
}

#[tauri::command]
pub async fn clean_remove(id: u32, st: State<'_, AppState>) -> Res<()> {
    st.clean.lock().await.items.retain(|i| i.id != id);
    Ok(())
}

#[tauri::command]
pub async fn clean_reset(st: State<'_, AppState>) -> Res<()> {
    st.clean.lock().await.items.clear();
    Ok(())
}

/// Cleans every file that can be cleaned and checks each copy again.
#[tauri::command]
pub async fn clean_run(st: State<'_, AppState>) -> Res<Vec<View>> {
    let mut g = st.clean.lock().await;
    let todo: Vec<(u32, Vec<u8>)> = g.items.iter().filter(|i| i.cleaned.is_none() && i.report.is_ok()).map(|i| (i.id, i.bytes.clone())).collect();
    let done = tokio::task::spawn_blocking(move || todo.into_iter().map(|(id, b)| (id, clean_verified(&b))).collect::<Vec<_>>()).await.map_err(e)?;
    for (id, r) in done {
        if let Some(it) = g.items.iter_mut().find(|i| i.id == id) {
            match r {
                Ok((_, out, after)) => it.cleaned = Some((out, after)),
                Err(err) => it.report = Err(err),
            }
        }
    }
    Ok(g.items.iter().map(view).collect())
}

/// "carta.docx" -> "carta.limpio.docx", as `valija limpiar` names it; never an existing file.
fn target(dir: &Path, name: &str, suffix: &str) -> PathBuf {
    // Only the last component, so a name can never point outside the folder.
    let name = Path::new(name).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "archivo".into());
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name.as_str(), ""),
    };
    for n in 1.. {
        let p = dir.join(if n == 1 { format!("{stem}.{suffix}{ext}") } else { format!("{stem}.{suffix}-{n}{ext}") });
        if std::fs::symlink_metadata(&p).is_err() {
            return p;
        }
    }
    unreachable!()
}

/// Saves the clean copies into `folder`. Files with data left get `suffix_partial`.
#[tauri::command]
pub async fn clean_save(folder: String, suffix: String, suffix_partial: String, st: State<'_, AppState>) -> Res<usize> {
    let g = st.clean.lock().await;
    let dir = PathBuf::from(folder);
    let mut n = 0;
    for it in &g.items {
        let Some((data, after)) = &it.cleaned else { continue };
        let p = target(&dir, &it.name, if after.is_clean() { &suffix } else { &suffix_partial });
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&p).map_err(|err| format!("{}: {err}", p.display()))?;
        std::io::Write::write_all(&mut f, data).map_err(|err| format!("{}: {err}", p.display()))?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_inside_the_folder_and_never_overwrite() {
        let d = tempfile::tempdir().unwrap();
        let a = target(d.path(), "../../etc/carta.docx", "limpio");
        assert_eq!(a, d.path().join("carta.limpio.docx"));
        std::fs::write(&a, b"x").unwrap();
        assert_eq!(target(d.path(), "carta.docx", "limpio"), d.path().join("carta.limpio-2.docx"));
        assert_eq!(target(d.path(), "LEEME", "limpio"), d.path().join("LEEME.limpio"));
        assert_eq!(percent_decode("fot%C3%B3%20a.jpg"), "fotó a.jpg");
        assert_eq!(percent_decode("100%"), "100%");
    }
}
