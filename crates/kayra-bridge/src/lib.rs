//! The Chrome bridge.
//!
//! Kayra drives the Chrome you actually browse with (your tabs, your sign-ins) through the
//! Kayra Bridge extension in `extension/kayra-bridge`. The extension connects to this crate's
//! WebSocket server and runs the commands it sends:
//!
//! ```text
//! Chrome ── Kayra Bridge extension ──ws://127.0.0.1:17893/kayra──▶ kayra.exe (this crate)
//!   extension → Kayra: {"type":"hello","version":"1.16.1"}   then {"type":"ping"} every 20 s
//!   Kayra → extension: {"id":7,"cmd":"tabs.list","args":{}}
//!   extension → Kayra: {"id":7,"ok":true,"result":[...]}  or  {"id":7,"ok":false,"error":"..."}
//! ```
//!
//! The wire format is the one the Python Kayra used, so the extension is unchanged. The full
//! list of commands lives in `extension/kayra-bridge/background.js` (`run()`); this crate uses
//! a small, general subset (see [`actions`]) and lets the brain combine them.
//!
//! Security:
//! * Listens on 127.0.0.1 only.
//! * Accepts a connection only when its `Origin` is the extension's fixed ID
//!   ([`EXTENSION_ID`], plus any IDs added in `[browser] extra_extension_ids`). Browsers set
//!   `Origin` themselves, so a web page cannot connect and drive your browser.
//! * One extension at a time: a new connection replaces the old one.
//! * Nothing is decided here. Every browser action reaches [`actions::run`] only after the
//!   safety gate in `kayra-policy` allowed it (or you said yes).

pub mod actions;
mod agent;
mod server;
mod settings;
mod sites;

pub use actions::run;
pub use server::{Bridge, BridgeError, Loopback, LoopbackRequest};
pub use settings::BridgeSettings;

/// The Kayra Bridge extension's ID, fixed by the public key in its manifest. The same on
/// every machine; no private key exists or is needed for an unpacked extension.
pub const EXTENSION_ID: &str = "gdllbbphfpgfcgmpjjklkkkpebimeeel";

/// The port the extension connects to (`PORTS` in `background.js`).
pub const DEFAULT_PORT: u16 = 17893;
