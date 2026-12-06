//! Arti: bootstrapping, hosting the mailbox as an onion service, and connecting to it.

use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use arti_client::config::TorClientConfigBuilder;
use arti_client::{TorClient, TorClientConfig};
use futures::StreamExt;
use safelog::DisplayRedacted;
use tor_cell::relaycell::msg::{Connected, End};
use tor_hsservice::config::OnionServiceConfigBuilder;
use tor_proto::stream::IncomingStreamRequest;
use tor_rtcompat::PreferredRuntime;
use valija_core::mailbox::Store;

pub type Client = Arc<TorClient<PreferredRuntime>>;

/// Most connections handled at once, so a flood cannot exhaust memory.
const MAX_CONNECTIONS: usize = 32;

fn config(dir: &Path) -> anyhow::Result<TorClientConfig> {
    // Arti's TLS needs one process-wide crypto backend; ignore "already installed".
    #[allow(deprecated)] // ring lacks post-quantum TLS; Tor link TLS is not where Valija relies on PQ (age pq does)
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut b = TorClientConfigBuilder::from_directories(dir.join("state"), dir.join("cache"));
    b.address_filter().allow_onion_addrs(true);
    Ok(b.build()?)
}

/// Starts Arti with its own state and cache under `dir`, and connects to the Tor network.
pub async fn connect(dir: &Path) -> anyhow::Result<Client> {
    TorClient::create_bootstrapped(config(dir)?).await.context("could not connect to the Tor network")
}

/// Like [`connect`], reporting progress (0.0–1.0) and, if the connection looks
/// blocked, a short explanation, so the interface can say what is happening.
/// How long to wait for Tor before giving up.
pub const BOOTSTRAP_LIMIT: std::time::Duration = std::time::Duration::from_secs(150);

pub async fn connect_with_progress(dir: &Path, progress: impl Fn(f32, Option<String>) + Send + 'static) -> anyhow::Result<Client> {
    let client = TorClient::builder().config(config(dir)?).create_unbootstrapped()?;
    let mut events = client.bootstrap_events();
    let watcher = tokio::spawn(async move {
        while let Some(s) = events.next().await {
            progress(s.as_frac(), s.blocked().map(|b| b.to_string()));
            if s.ready_for_traffic() {
                break;
            }
        }
    });
    // Without a limit a blocked network would leave the interface waiting forever.
    let r = match tokio::time::timeout(BOOTSTRAP_LIMIT, client.bootstrap()).await {
        Ok(r) => r.context("could not connect to the Tor network"),
        Err(_) => Err(anyhow::anyhow!("could not connect to the Tor network: timed out")),
    };
    watcher.abort();
    r.map(|_| client)
}

/// Hosts the mailbox as an onion service. Calls `ready` with its address once published,
/// then serves until the client stops. The onion key is kept in Arti's keystore under
/// `dir`, so the address stays the same across restarts.
pub async fn host(client: &Client, store: Arc<Store>, ready: impl FnOnce(String) + Send) -> anyhow::Result<()> {
    let cfg = OnionServiceConfigBuilder::default().nickname("valija".parse()?).build()?;
    let (svc, rend) = client.launch_onion_service(cfg)?.context("onion service disabled")?;
    let onion = svc.onion_address().context("no onion address")?.display_unredacted().to_string();
    ready(onion);
    let limit = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    let mut streams = tor_hsservice::handle_rend_requests(rend);
    while let Some(req) = streams.next().await {
        let wanted = matches!(req.request(), IncomingStreamRequest::Begin(b) if b.port().get() == 80);
        if !wanted {
            let _ = req.reject(End::new_misc()).await;
            continue;
        }
        let Ok(permit) = limit.clone().try_acquire_owned() else {
            let _ = req.reject(End::new_misc()).await;
            continue;
        };
        let store = store.clone();
        tokio::spawn(async move {
            if let Ok(stream) = req.accept(Connected::new_empty()).await {
                crate::http::serve_connection(stream, store).await;
            }
            drop(permit);
        });
    }
    drop(svc);
    Ok(())
}

/// Opens a Tor stream to a mailbox address (with or without ".onion" and "http://").
pub async fn open(client: &Client, address: &str) -> anyhow::Result<(arti_client::DataStream, String)> {
    let host = normalize_address(address)?;
    let stream = client.connect((host.as_str(), 80)).await.context("could not reach the mailbox: it may be switched off, or the address may be wrong")?;
    Ok((stream, host))
}

/// "http://ABC...xyz.onion/" -> "abc...xyz.onion". Only v3 onion addresses are accepted.
pub fn normalize_address(address: &str) -> anyhow::Result<String> {
    let a = address.trim().trim_start_matches("http://").trim_start_matches("https://");
    let a = a.split('/').next().unwrap_or("").to_lowercase();
    let a = if a.ends_with(".onion") { a } else { format!("{a}.onion") };
    let label = a.trim_end_matches(".onion");
    anyhow::ensure!(
        label.len() == 56 && label.chars().all(|c| c.is_ascii_lowercase() || ('2'..='7').contains(&c)),
        "that is not a valid onion address"
    );
    Ok(a)
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses() {
        let good = "a".repeat(52) + "dqid";
        assert_eq!(super::normalize_address(&format!("http://{}.ONION/", good.to_uppercase())).unwrap(), format!("{good}.onion"));
        assert!(super::normalize_address("example.com").is_err());
        assert!(super::normalize_address(&"a".repeat(56).replace('a', "1")).is_err());
    }
}
