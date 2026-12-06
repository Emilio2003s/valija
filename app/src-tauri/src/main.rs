// Valija desktop. Two roles in one app:
//  * Enviar (the source): check the computer, clean files, pack, encrypt and send them
//    to a mailbox through Tor, then read replies with a codename.
//  * Recibir (the newsroom): create the mailbox, publish it as an onion service, read
//    and answer what arrives.
// All network traffic goes through Arti (Tor). The window itself has no network access.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clean;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tokio::sync::Mutex;
use valija_core::crypto::{self, MailboxIdentity};
use valija_core::mailbox::{self, Store};
use valija_core::pack::{self, Package, PackedFile};
use valija_core::prepare::{self, Prepared, Status};
use valija_core::{codename, device, verify};
use valija_net::{http, tor};

pub(crate) type Res<T> = Result<T, String>;
pub(crate) fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[derive(Default)]
pub(crate) struct CleanState {
    pub(crate) seq: u32,
    pub(crate) items: Vec<clean::Item>,
}

pub(crate) struct AppState {
    /// The source's Tor state lives in a temporary folder that is deleted on exit,
    /// so the computer keeps no record of having used Tor. The exit path of the window
    /// system ends the process without running destructors, so it is deleted explicitly
    /// on `RunEvent::Exit`, and leftovers of a crash are deleted at the next start.
    source_dir: PathBuf,
    /// Held locked while the app runs, so another instance does not take the folder for a leftover.
    _source_lock: std::fs::File,
    source_tor: Mutex<Option<tor::Client>>,
    files: Mutex<Vec<Prepared>>,
    mailbox_dir: PathBuf,
    mailbox_tor: Mutex<Option<tor::Client>>,
    onion: Mutex<Option<String>>,
    key: Mutex<Option<MailboxIdentity>>,
    clean: Mutex<CleanState>,
}

#[derive(Serialize, Clone)]
struct TorProgress {
    role: &'static str,
    frac: f32,
    blocked: Option<String>,
}

async fn source_client(app: &AppHandle, st: &AppState) -> Res<tor::Client> {
    let mut g = st.source_tor.lock().await;
    if let Some(c) = g.as_ref() {
        return Ok(c.clone());
    }
    let h = app.clone();
    let c = tor::connect_with_progress(&st.source_dir, move |frac, blocked| {
        let _ = h.emit("tor", TorProgress { role: "source", frac, blocked });
    })
    .await
    .map_err(e)?;
    *g = Some(c.clone());
    Ok(c)
}

// ---------- source

#[derive(Serialize)]
struct FileView {
    name: String,
    size: usize,
    status: Status,
}

const SOURCE_PREFIX: &str = "valija-app-fuente-";

/// Deletes source Tor folders left by an instance that crashed or was killed: those whose
/// lock nobody holds.
fn remove_old_source_dirs() {
    let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if !e.file_name().to_string_lossy().starts_with(SOURCE_PREFIX) || !p.is_dir() {
            continue;
        }
        let free = match std::fs::File::open(p.join("lock")) {
            Ok(f) => f.try_lock().is_ok(),
            // No lock yet: only if it is not being created right now.
            Err(_) => e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() > 60),
        };
        if free {
            let _ = std::fs::remove_dir_all(&p);
        }
    }
}

fn new_source_dir() -> std::io::Result<(PathBuf, std::fs::File)> {
    let dir = tempfile::Builder::new().prefix(SOURCE_PREFIX).tempdir()?.keep();
    let lock = std::fs::File::create(dir.join("lock"))?;
    lock.lock()?;
    Ok((dir, lock))
}

#[tauri::command]
async fn add_files(paths: Vec<String>, st: State<'_, AppState>) -> Res<(Vec<FileView>, Vec<device::Warning>)> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    // Will it all fit in one package? Checked from the sizes, before reading anything.
    {
        let mut sizes: Vec<u64> = st.files.lock().await.iter().map(|f| f.bytes.len() as u64).collect();
        for p in &paths {
            sizes.push(std::fs::metadata(p).map_err(|err| format!("{}: {err}", p.display()))?.len());
        }
        pack::check_fits(&sizes, 0).map_err(e)?;
    }
    let warnings = {
        let refs: Vec<&Path> = paths.iter().map(|p| p.as_path()).collect();
        device::check(&refs)
    };
    let prepared = tokio::task::spawn_blocking(move || -> Res<Vec<Prepared>> {
        paths
            .iter()
            .map(|p| {
                let bytes = std::fs::read(p).map_err(|err| format!("{}: {err}", p.display()))?;
                let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                Ok(prepare::prepare(&name, &bytes))
            })
            .collect()
    })
    .await
    .map_err(e)??;
    let mut files = st.files.lock().await;
    files.extend(prepared);
    Ok((view(&files), warnings))
}

fn view(files: &[Prepared]) -> Vec<FileView> {
    files.iter().map(|f| FileView { name: f.name.clone(), size: f.bytes.len(), status: f.status.clone() }).collect()
}

#[tauri::command]
async fn remove_file(index: usize, st: State<'_, AppState>) -> Res<Vec<FileView>> {
    let mut files = st.files.lock().await;
    if index < files.len() {
        files.remove(index);
    }
    Ok(view(&files))
}

#[tauri::command]
fn device_check() -> Vec<device::Warning> {
    device::check(&[])
}

#[derive(Serialize)]
struct MailboxView {
    host: String,
    name: String,
    code: String,
}

#[tauri::command]
async fn lookup(address: String, app: AppHandle, st: State<'_, AppState>) -> Res<MailboxView> {
    tor::normalize_address(&address).map_err(e)?; // fail before waiting for Tor
    let client = source_client(&app, &st).await?;
    let (s, host) = tor::open(&client, &address).await.map_err(e)?;
    let info = http::fetch_info(s, &host).await.map_err(e)?;
    Ok(MailboxView { code: verify::code(&host, &info.recipient), host, name: info.name })
}

#[derive(Serialize)]
struct Sent {
    codename: String,
    bytes: usize,
}

/// Sends what was added. `code` is the verification code the source saw and confirmed;
/// it is checked again here against the mailbox reached now, and nothing leaves if it
/// differs. Files that could not be cleaned go only with `force` (the "send them anyway"
/// box), whatever the interface shows.
#[tauri::command]
async fn send(address: String, message: String, neutral: bool, code: String, force: bool, app: AppHandle, st: State<'_, AppState>) -> Res<Sent> {
    if !force && st.files.lock().await.iter().any(|f| !f.status.is_clean()) {
        return Err(format!("some files could not be cleaned: {}", prepare::UNCLEAN_RISK));
    }
    let client = source_client(&app, &st).await?;
    let (s, host) = tor::open(&client, &address).await.map_err(e)?;
    let info = http::fetch_info(s, &host).await.map_err(e)?;
    if !verify::matches(&code, &host, &info.recipient) {
        return Err("the verification code does not match: this may not be the mailbox you think. Nothing was sent.".into());
    }
    let phrase = codename::generate();
    let me = tokio::task::spawn_blocking({
        let p = phrase.clone();
        move || codename::derive(&p)
    })
    .await
    .map_err(e)?
    .map_err(e)?;
    let files: Vec<PackedFile> = st
        .files
        .lock()
        .await
        .iter()
        .enumerate()
        .map(|(i, f)| PackedFile { name: if neutral { prepare::neutral_name(i, &f.name) } else { f.name.clone() }, bytes: f.bytes.clone() })
        .collect();
    let pkg = Package { message, files, reply_to: Some(me.recipient.to_string()) };
    let frame = tokio::task::spawn_blocking(move || -> Res<Vec<u8>> {
        let r = crypto::Recipient::parse(&info.recipient).map_err(e)?;
        crypto::seal(&pkg.encode().map_err(e)?, &r).map_err(e)
    })
    .await
    .map_err(e)??;
    let bytes = frame.len();
    let (s, _) = tor::open(&client, &address).await.map_err(e)?;
    http::submit(s, &host, frame).await.map_err(e)?;
    st.files.lock().await.clear();
    Ok(Sent { codename: phrase, bytes })
}

#[tauri::command]
async fn replies(address: String, phrase: String, app: AppHandle, st: State<'_, AppState>) -> Res<Vec<String>> {
    let me = tokio::task::spawn_blocking(move || codename::derive(&phrase)).await.map_err(e)?.map_err(e)?;
    let client = source_client(&app, &st).await?;
    let (s, host) = tor::open(&client, &address).await.map_err(e)?;
    let list = http::fetch_replies(s, &host, &me.token).await.map_err(e)?;
    Ok(mailbox::open_replies(&list, &me))
}

#[tauri::command]
fn codename_valid(phrase: String) -> bool {
    codename::normalize(&phrase).is_ok()
}

// ---------- newsroom

#[derive(Serialize)]
struct BoxStatus {
    exists: bool,
    name: Option<String>,
    onion: Option<String>,
    code: Option<String>,
    unlocked: bool,
}

#[tauri::command]
async fn mailbox_status(st: State<'_, AppState>) -> Res<BoxStatus> {
    let store = Store::open(&st.mailbox_dir).ok();
    let onion = st.onion.lock().await.clone();
    Ok(BoxStatus {
        exists: store.is_some(),
        name: store.as_ref().map(|s| s.config.name.clone()),
        code: match (&onion, &store) {
            (Some(o), Some(s)) => Some(verify::code(o, &s.config.recipient)),
            _ => None,
        },
        onion,
        unlocked: st.key.lock().await.is_some(),
    })
}

#[tauri::command]
async fn mailbox_create(name: String, passphrase: String, st: State<'_, AppState>) -> Res<()> {
    let dir = st.mailbox_dir.clone();
    let (_, key) = tokio::task::spawn_blocking(move || Store::create(&dir, &name, &passphrase)).await.map_err(e)?.map_err(e)?;
    *st.key.lock().await = Some(key);
    Ok(())
}

#[tauri::command]
async fn mailbox_unlock(passphrase: String, st: State<'_, AppState>) -> Res<()> {
    let dir = st.mailbox_dir.clone();
    let key = tokio::task::spawn_blocking(move || Store::open(&dir)?.unlock(&passphrase)).await.map_err(e)?.map_err(e)?;
    *st.key.lock().await = Some(key);
    Ok(())
}

#[tauri::command]
async fn mailbox_lock(st: State<'_, AppState>) -> Res<()> {
    *st.key.lock().await = None;
    Ok(())
}

/// Connects to Tor and publishes the mailbox. Returns once the address is known;
/// the service keeps running in the background while the app is open.
#[tauri::command]
async fn mailbox_open(app: AppHandle, st: State<'_, AppState>) -> Res<String> {
    if let Some(o) = st.onion.lock().await.clone() {
        return Ok(o);
    }
    let mut guard = st.mailbox_tor.lock().await;
    let client = match guard.as_ref() {
        Some(c) => c.clone(),
        None => {
            let h = app.clone();
            let c = tor::connect_with_progress(&st.mailbox_dir.join("tor"), move |frac, blocked| {
                let _ = h.emit("tor", TorProgress { role: "mailbox", frac, blocked });
            })
            .await
            .map_err(e)?;
            *guard = Some(c.clone());
            c
        }
    };
    drop(guard);
    let store = Arc::new(Store::open(&st.mailbox_dir).map_err(e)?);
    store.remove_partial().map_err(e)?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = tor::host(&client, store, move |a| {
            let _ = tx.send(a);
        })
        .await
        {
            // The service is down: forget the address so the interface stops saying "open".
            *h.state::<AppState>().onion.lock().await = None;
            let _ = h.emit("mailbox-error", err.to_string());
        }
    });
    let onion = rx.await.map_err(|_| "the onion service did not start".to_string())?;
    let mut store = Store::open(&st.mailbox_dir).map_err(e)?;
    store.set_onion(&onion).map_err(e)?;
    *st.onion.lock().await = Some(onion.clone());
    Ok(onion)
}

#[derive(Serialize)]
struct Item {
    id: String,
    message: String,
    files: Vec<(String, usize)>,
    can_reply: bool,
}

#[tauri::command]
async fn mailbox_list(st: State<'_, AppState>) -> Res<Vec<Item>> {
    let key = st.key.lock().await.clone().ok_or("locked")?;
    let dir = st.mailbox_dir.clone();
    tokio::task::spawn_blocking(move || -> Res<Vec<Item>> {
        let store = Store::open(&dir).map_err(e)?;
        let mut out = vec![];
        for entry in store.list().map_err(e)? {
            match store.read(&entry.id, &key) {
                Ok(p) => out.push(Item {
                    id: entry.id,
                    message: p.message,
                    files: p.files.iter().map(|f| (f.name.clone(), f.bytes.len())).collect(),
                    can_reply: p.reply_to.is_some(),
                }),
                Err(_) => continue,
            }
        }
        Ok(out)
    })
    .await
    .map_err(e)?
}

/// Writes one submission (message and files) into a new subfolder of `folder`.
#[tauri::command]
async fn mailbox_save(id: String, folder: String, st: State<'_, AppState>) -> Res<String> {
    let key = st.key.lock().await.clone().ok_or("locked")?;
    let dir = st.mailbox_dir.clone();
    tokio::task::spawn_blocking(move || -> Res<String> {
        let store = Store::open(&dir).map_err(e)?;
        let p = store.read(&id, &key).map_err(e)?;
        let mut out = Path::new(&folder).join(format!("valija-{}", &id[..8]));
        let mut n = 2;
        while out.exists() {
            out = Path::new(&folder).join(format!("valija-{}-{n}", &id[..8]));
            n += 1;
        }
        pack::create_private_dir(&out).map_err(e)?;
        p.write_to(&out).map_err(e)?;
        Ok(out.display().to_string())
    })
    .await
    .map_err(e)?
}

#[tauri::command]
async fn mailbox_reply(id: String, text: String, st: State<'_, AppState>) -> Res<()> {
    let key = st.key.lock().await.clone().ok_or("locked")?;
    let dir = st.mailbox_dir.clone();
    tokio::task::spawn_blocking(move || {
        let store = Store::open(&dir).map_err(e)?;
        let p = store.read(&id, &key).map_err(e)?;
        store.reply(&p, &text).map_err(e)
    })
    .await
    .map_err(e)?
}

#[tauri::command]
async fn mailbox_delete(id: String, st: State<'_, AppState>) -> Res<()> {
    let dir = st.mailbox_dir.clone();
    Store::open(&dir).map_err(e)?.delete(&id).map_err(e)
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data)?;
            remove_old_source_dirs();
            let (source_dir, lock) = new_source_dir()?;
            app.manage(AppState {
                source_dir,
                _source_lock: lock,
                source_tor: Mutex::new(None),
                files: Mutex::new(vec![]),
                mailbox_dir: data.join("buzon"),
                mailbox_tor: Mutex::new(None),
                onion: Mutex::new(None),
                key: Mutex::new(None),
                clean: Mutex::new(CleanState::default()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            clean::clean_add,
            clean::clean_add_bytes,
            clean::clean_redacted,
            clean::clean_remove,
            clean::clean_reset,
            clean::clean_run,
            clean::clean_save,
            add_files,
            remove_file,
            device_check,
            lookup,
            send,
            replies,
            codename_valid,
            mailbox_status,
            mailbox_create,
            mailbox_unlock,
            mailbox_lock,
            mailbox_open,
            mailbox_list,
            mailbox_save,
            mailbox_reply,
            mailbox_delete
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Valija");
    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Some(st) = app.try_state::<AppState>()
        {
            let _ = std::fs::remove_dir_all(&st.source_dir);
        }
    });
}
