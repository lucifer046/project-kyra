//! Kyra in the Chrome you actually browse with (your tabs, your sign-ins), through
//! [Open Browser Use](https://github.com/iFurySt/open-browser-use) (OBU).
//!
//! ```text
//! kyra.exe ── stdio ──▶ open-browser-use mcp ── local socket ──▶ OBU's host ──▶ OBU's Chrome extension
//! ```
//!
//! * `obu.rs` finds and runs OBU, borrows a tab for a job and gives it back.
//! * `commands.rs` turns Kyra's few general commands (`tabs.list`, `page.click`...) into OBU
//!   calls; what happens inside a page is `page.js`.
//! * [`actions`], `agent.rs` and `sites.rs` turn a `browser.*` action into commands and a
//!   sentence.
//!
//! Security:
//! * Nothing is decided here. Every browser action reaches [`actions::run`] only after the
//!   safety gate in `kyra-policy` allowed it (or you said yes).
//! * The brain never gets OBU itself, whose raw commands would go around the gate.
//! * Kyra opens no port for the browser: OBU is a child process on a pipe.

pub mod actions;
mod agent;
mod browser;
mod commands;
mod obu;
mod settings;
mod sites;

pub use actions::run;
pub use browser::{Browser, BrowserError};
pub use obu::find_program;
pub use settings::BrowserSettings;
