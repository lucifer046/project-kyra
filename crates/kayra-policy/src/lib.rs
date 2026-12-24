//! Kayra's safety gate.
//!
//! Every action, whether it came from the local router or from a tool call Claude made, passes
//! through [`classify`] before anything touches the machine. The rules are ported from the
//! Python version's `automation/policy.py` (V22). Nothing in this crate calls a model, does I/O
//! or depends on Windows, so it is fully unit tested on any platform.
//!
//! Design rules carried over from the Python version:
//! * The brain never reaches the operating system. It produces intent; this crate decides.
//! * A confirmation authorises exactly one action, bound by fingerprint, and it expires.
//! * A power action (shut down, restart, sign out, sleep) needs the computer named explicitly.
//! * Everything is bounded: one pending confirmation, a fixed-size audit ring.

mod action;
mod audit;
mod classify;
mod confirm;
mod power;
mod shell;

pub use action::{Action, ActionResult, Status};
pub use audit::{AuditEntry, AuditRing};
pub use classify::{Risk, Verdict, classify};
pub use confirm::{ConfirmReply, Confirmations, read_confirmation_reply};
pub use power::{PowerTarget, resolve_power_target};
pub use shell::{classify_shell, is_protected_path};
