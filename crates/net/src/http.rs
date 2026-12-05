//! The mailbox's HTTP interface and its client.
//!
//! ```text
//! GET  /                      a short page for people who open the address in Tor Browser
//! GET  /v1/info               {"name", "recipient", "protocol"}
//! POST /v1/submit             body: one sealed frame of an allowed size
//! GET  /v1/replies/<token>    {"replies": [base64 frame, ...]}
//! ```

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use valija_core::mailbox::{MAX_UPLOAD, Store};

pub const PROTOCOL: u32 = 1;
const TIMEOUT: Duration = Duration::from_secs(600);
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
        (&Method::GET, "/") => respond(StatusCode::OK, "text/html; charset=utf-8", PAGE.replace("{{name}}", &html_escape(&store.config.name))),
        (&Method::GET, "/v1/info") => json(
            StatusCode::OK,
            &Info { name: store.config.name.clone(), recipient: store.config.recipient.clone(), protocol: PROTOCOL },
        ),
        (&Method::POST, "/v1/submit") => {
            let body = match Limited::new(req.into_body(), MAX_UPLOAD).collect().await {
                Ok(b) => b.to_bytes(),
                Err(_) => return err(StatusCode::PAYLOAD_TOO_LARGE, "too large"),
            };
            let s = store.clone();
            match tokio::task::spawn_blocking(move || s.accept(&body)).await {
                Ok(Ok(_)) => json(StatusCode::CREATED, &serde_json::json!({ "ok": true })),
                Ok(Err(_)) => err(StatusCode::BAD_REQUEST, "not a valid package"),
                Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "internal"),
            }
        }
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
    let conn = hyper::server::conn::http1::Builder::new().max_buf_size(64 * 1024).serve_connection(TokioIo::new(io), svc);
    let _ = tokio::time::timeout(TIMEOUT, conn).await;
}

/// One HTTP request over an already open stream to the mailbox.
async fn request<S>(io: S, req: Request<Full<Bytes>>) -> anyhow::Result<(StatusCode, Bytes)>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(io)).await?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let res = tokio::time::timeout(TIMEOUT, sender.send_request(req)).await??;
    let status = res.status();
    let body = Limited::new(res.into_body(), MAX_UPLOAD * 4).collect().await.map_err(|e| anyhow::anyhow!("{e}"))?.to_bytes();
    Ok((status, body))
}

fn get(host: &str, path: &str) -> Request<Full<Bytes>> {
    Request::get(path).header("host", host).body(Full::new(Bytes::new())).unwrap()
}

pub async fn fetch_info<S>(io: S, host: &str) -> anyhow::Result<Info>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (status, body) = request(io, get(host, "/v1/info")).await?;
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
    let (status, body) = request(io, req).await?;
    anyhow::ensure!(status == StatusCode::CREATED, "the mailbox refused the package ({status}): {}", String::from_utf8_lossy(&body));
    Ok(())
}

pub async fn fetch_replies<S>(io: S, host: &str, token: &str) -> anyhow::Result<Vec<Vec<u8>>>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (status, body) = request(io, get(host, &format!("/v1/replies/{token}"))).await?;
    anyhow::ensure!(status == StatusCode::OK, "the mailbox answered {status}");
    let r: Replies = serde_json::from_slice(&body)?;
    r.replies.iter().map(|b| B64.decode(b).map_err(Into::into)).collect()
}
