//! Valija over Tor.
//!
//! The newsroom's mailbox is an onion service hosted inside the app with Arti (the Rust
//! implementation of Tor): no server to rent, no port to open, no address to hide.
//! Sources reach it through Tor, from the Valija app or from Tor Browser.
//!
//! The HTTP layer is plain HTTP/1.1 over the onion connection (Tor already encrypts and
//! authenticates it end to end) and is the same whether the bytes travel over Tor or,
//! in tests, over a local socket.

pub mod http;
pub mod tor;

pub use http::{Info, PROTOCOL};
