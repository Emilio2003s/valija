//! The mailbox's HTTP interface and its client.
//!
//! ```text
//! GET  /                      a short page for people who open the address in Tor Browser
//! GET  /v1/info               {"name", "recipient", "protocol"}
//! POST /v1/submit             body: one sealed frame of an allowed size
//! GET  /v1/replies/<token>    {"replies": [base64 frame, ...]}
//! ```
//!
//! Each connection serves one request. Headers must arrive within 30 s, a connection
//! that moves no bytes for 60 s is closed, and after the first minute it must keep an
//! average of 8 KiB/s, so idle or trickling connections cannot hold the 32 slots.
//! Uploads go to disk as they arrive; a connection holds at most a few buffers in memory.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use base64::Engine;
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::Instant;
use valija_core::mailbox::{MAX_UPLOAD, MAX_REPLIES, Store};

/// 2: frames carry room for age's per-chunk tags, so the 256 MiB bucket works.
pub const PROTOCOL: u32 = 2;
/// How long the client waits for an answer.
const TIMEOUT: Duration = Duration::from_secs(600);
/// The whole request header must arrive within this time.
pub const HEADER_TIMEOUT: Duration = Duration::from_secs(30);
/// A connection that moves no byte for this long is closed.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// After this grace period a connection must average [`MIN_RATE`].
const GRACE: Duration = Duration::from_secs(60);
/// Bytes per second, in and out together.
const MIN_RATE: u64 = 8 * 1024;
/// Most bytes the client reads from a mailbox's answer.
const MAX_INFO: usize = 64 * 1024;
const MAX_REPLIES_BODY: usize = MAX_REPLIES * 512 * 1024;
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Info {
    pub name: String,
    pub recipient: String,
    pub protocol: u32,
}

#[derive(Serialize, Deserialize)]
struct Replies {
    replies: Vec<String>,
}

fn respond(status: StatusCode, ctype: &str, body: impl Into<Bytes>) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header("content-type", ctype)
        .header("cache-control", "no-store")
        .header("referrer-policy", "no-referrer")
        .header("x-content-type-options", "nosniff")
        .header("content-security-policy", "default-src 'none'; style-src 'unsafe-inline'")
        .body(Full::new(body.into()))
        .unwrap()
}

fn json(status: StatusCode, v: &impl Serialize) -> Response<Full<Bytes>> {
    respond(status, "application/json", serde_json::to_vec(v).unwrap())
}

fn err(status: StatusCode, msg: &str) -> Response<Full<Bytes>> {
    json(status, &serde_json::json!({ "ok": false, "error": msg }))
}

const PAGE: &str = include_str!("page.html");

async fn route(store: Arc<Store>, req: Request<Incoming>) -> Response<Full<Bytes>> {
    let path = req.uri().path().to_string();
    match (req.method(), path.as_str()) {
        (&Method::GET | &Method::HEAD, "/") => respond(StatusCode::OK, "text/html; charset=utf-8", PAGE.replace("{{name}}", &html_escape(&store.config.name))),
        (&Method::GET, "/v1/info") => json(
            StatusCode::OK,
            &Info { name: store.config.name.clone(), recipient: store.config.recipient.clone(), protocol: PROTOCOL },
        ),
        (&Method::POST, "/v1/submit") => submit_route(store, req).await,
        (&Method::GET, p) if p.starts_with("/v1/replies/") => {
            let token = p.trim_start_matches("/v1/replies/").to_string();
            let s = store.clone();
            match tokio::task::spawn_blocking(move || s.replies(&token)).await {
                Ok(Ok(list)) => json(StatusCode::OK, &Replies { replies: list.iter().map(|c| B64.encode(c)).collect() }),
                _ => err(StatusCode::BAD_REQUEST, "invalid token"),
            }
        }
        _ => err(StatusCode::NOT_FOUND, "not found"),
    }
}

/// Streams an upload to disk. The size must be announced (Content-Length) and is checked,
/// with the quota and the free disk, before the first byte of the body is read.
async fn submit_route(store: Arc<Store>, req: Request<Incoming>) -> Response<Full<Bytes>> {
    use valija_core::Error;
    let len = req.headers().get(hyper::header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    let Some(len) = len else {
        return err(StatusCode::LENGTH_REQUIRED, "length required");
    };
    if len > MAX_UPLOAD as u64 {
        return err(StatusCode::PAYLOAD_TOO_LARGE, "too large");
    }
    let s = store.clone();
    let mut up = match tokio::task::spawn_blocking(move || s.begin_upload(len)).await {
        Ok(Ok(u)) => u,
        Ok(Err(Error::Full)) => return err(StatusCode::INSUFFICIENT_STORAGE, "mailbox full"),
        Ok(Err(Error::TooLarge(..))) => return err(StatusCode::PAYLOAD_TOO_LARGE, "too large"),
        Ok(Err(Error::Invalid(_))) => return err(StatusCode::BAD_REQUEST, "not a valid package"),
        _ => return err(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
    };
    let mut body = req.into_body();
    while let Some(frame) = body.frame().await {
        let Ok(frame) = frame else {
            return err(StatusCode::BAD_REQUEST, "the upload was cut: nothing was received");
        };
        if let Some(data) = frame.data_ref()
            && up.write(data).is_err()
        {
            return err(StatusCode::BAD_REQUEST, "not a valid package");
        }
    }
    match tokio::task::spawn_blocking(move || up.finish()).await {
        Ok(Ok(_)) => json(StatusCode::CREATED, &serde_json::json!({ "ok": true })),
        Ok(Err(_)) => err(StatusCode::BAD_REQUEST, "not a valid package"),
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
    }
}

/// A stream that counts the bytes it moves, for the idle and minimum-rate watchdog.
struct Metered<S> {
    inner: S,
    moved: Arc<AtomicU64>,
}

impl<S: AsyncRead + Unpin> AsyncRead for Metered<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let r = Pin::new(&mut self.inner).poll_read(cx, buf);
        self.moved.fetch_add((buf.filled().len() - before) as u64, Ordering::Relaxed);
        r
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Metered<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        let r = Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = r {
            self.moved.fetch_add(n as u64, Ordering::Relaxed);
        }
        r
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Returns when the connection has been idle too long or too slow on average.
async fn watchdog(moved: Arc<AtomicU64>) {
    let start = Instant::now();
    let (mut last, mut last_change) = (0, start);
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let now = Instant::now();
        let n = moved.load(Ordering::Relaxed);
        if n != last {
            (last, last_change) = (n, now);
        }
        if now - last_change >= IDLE_TIMEOUT {
            return;
        }
        let elapsed = now - start;
        if elapsed > GRACE && n < MIN_RATE * (elapsed - GRACE).as_secs() {
            return;
        }
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Serves one connection (an onion stream, or a local socket in tests).
pub async fn serve_connection<S>(io: S, store: Arc<Store>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let svc = hyper::service::service_fn(move |req| {
        let store = store.clone();
        async move { Ok::<_, std::convert::Infallible>(route(store, req).await) }
    });
    let moved = Arc::new(AtomicU64::new(0));
    let io = Metered { inner: io, moved: moved.clone() };
    let conn = hyper::server::conn::http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIMEOUT)
        .keep_alive(false)
        // The Date header would reveal the clock of the newsroom's computer.
        .auto_date_header(false)
        .max_buf_size(64 * 1024)
        .serve_connection(TokioIo::new(io), svc);
    tokio::select! {
        _ = conn => {}
        _ = watchdog(moved) => {}
    }
}

/// One HTTP request over an already open stream to the mailbox.
async fn request<S>(io: S, req: Request<Full<Bytes>>, limit: usize) -> anyhow::Result<(StatusCode, Bytes)>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(io)).await?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let res = tokio::time::timeout(TIMEOUT, sender.send_request(req)).await??;
    let status = res.status();
    let body = Limited::new(res.into_body(), limit).collect().await.map_err(|e| anyhow::anyhow!("{e}"))?.to_bytes();
    Ok((status, body))
}

fn get(host: &str, path: &str) -> Request<Full<Bytes>> {
    Request::get(path).header("host", host).body(Full::new(Bytes::new())).unwrap()
}

pub async fn fetch_info<S>(io: S, host: &str) -> anyhow::Result<Info>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (status, body) = request(io, get(host, "/v1/info"), MAX_INFO).await?;
    anyhow::ensure!(status == StatusCode::OK, "the mailbox answered {status}");
    let info: Info = serde_json::from_slice(&body)?;
    anyhow::ensure!(info.protocol == PROTOCOL, "this mailbox uses a different version of Valija");
    Ok(info)
}

pub async fn submit<S>(io: S, host: &str, frame: Vec<u8>) -> anyhow::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let req = Request::post("/v1/submit")
        .header("host", host)
        .header("content-type", "application/octet-stream")
        .body(Full::new(Bytes::from(frame)))
        .unwrap();
    let (status, body) = request(io, req, MAX_INFO).await.map_err(|e| anyhow::anyhow!("the package was not received: the connection was cut ({e})"))?;
    if status != StatusCode::CREATED {
        let why: String = String::from_utf8_lossy(&body).chars().take(200).collect();
        anyhow::bail!("the mailbox refused the package ({status}): {why}");
    }
    Ok(())
}

pub async fn fetch_replies<S>(io: S, host: &str, token: &str) -> anyhow::Result<Vec<Vec<u8>>>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (status, body) = request(io, get(host, &format!("/v1/replies/{token}")), MAX_REPLIES_BODY).await?;
    anyhow::ensure!(status == StatusCode::OK, "the mailbox answered {status}");
    let r: Replies = serde_json::from_slice(&body)?;
    r.replies.iter().map(|b| B64.decode(b).map_err(Into::into)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn store() -> (tempfile::TempDir, Arc<Store>) {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = Store::create(dir.path(), "Prueba", "una frase larga de prueba").unwrap();
        (dir, Arc::new(s))
    }

    /// Sends `sent`, then waits for the server to close; returns the answer and when it closed.
    async fn talk(sent: &[u8]) -> (String, Duration) {
        let (_dir, store) = store();
        let (mut client, server) = tokio::io::duplex(1 << 20);
        tokio::spawn(serve_connection(server, store));
        let start = Instant::now();
        client.write_all(sent).await.unwrap();
        let mut out = vec![];
        let _ = client.read_to_end(&mut out).await;
        (String::from_utf8_lossy(&out).to_string(), start.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn partial_headers_are_cut_after_30_s() {
        let (_, t) = talk(b"GET / HTTP/1.1\r\nHost: x\r\nX-A: ").await;
        assert!(t >= HEADER_TIMEOUT && t < HEADER_TIMEOUT + Duration::from_secs(5), "{t:?}");
        let (_, t) = talk(b"").await;
        assert!(t <= HEADER_TIMEOUT + Duration::from_secs(5), "{t:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_stalled_upload_is_cut() {
        let (out, t) = talk(b"POST /v1/submit HTTP/1.1\r\nHost: x\r\nContent-Length: 131088\r\n\r\nVALIJA").await;
        assert!(t >= IDLE_TIMEOUT && t < IDLE_TIMEOUT + Duration::from_secs(5), "{t:?} {out}");
    }

    #[tokio::test]
    async fn no_date_header_head_works_and_huge_uploads_are_refused_at_once() {
        let (out, _) = talk(b"HEAD / HTTP/1.1\r\nHost: x\r\n\r\n").await;
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        assert!(!out.to_lowercase().contains("\ndate:"), "{out}");
        let (out, t) = talk(b"POST /v1/submit HTTP/1.1\r\nHost: x\r\nContent-Length: 99999999999\r\n\r\n").await;
        assert!(out.starts_with("HTTP/1.1 413"), "{out}");
        assert!(t < Duration::from_secs(5));
        let (out, _) = talk(b"POST /v1/submit HTTP/1.1\r\nHost: x\r\nContent-Length: 1000\r\n\r\n").await;
        assert!(out.starts_with("HTTP/1.1 400"), "{out}");
    }
}
