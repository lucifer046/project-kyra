//! Routines: a trigger plus steps, saved in `%APPDATA%\Kayra\routines.toml`.
//!
//! ```toml
//! [[routine]]
//! name = "Shut down after the download"
//! once = true                                   # delete it after it runs
//! trigger = { kind = "download_finished" }
//! approved = ["system.shutdown|computer|power_target=computer"]
//!
//! [[routine.steps]]
//! kind = "action"
//! tool = "power"
//! args = { command = "shutdown" }
//! ```
//!
//! This crate is pure data and logic, with no Windows code, so all of it is tested anywhere:
//!
//! * [`model`]: the file format ([`Routine`], [`Trigger`], [`Step`]), validation and spoken
//!   descriptions.
//! * [`store`]: reading and writing the file (atomic, with a `.bak` of the previous version).
//! * [`schedule`]: when a time trigger is next due.
//! * [`engine`]: given what the PC looks like now ([`Snapshot`]), which routines fire.
//! * [`probe`]: the platform-independent parts of reading the PC (processes, downloads).
//!
//! Running the steps is the core's job (`kayra-core/src/routines.rs`): every step goes
//! through the same safety gate as a spoken command. Risky steps are approved once, when the
//! routine is saved; their action fingerprints are kept in `approved`.
//!
//! Claude creates routines with the `create_routine` tool, so "when this download finishes,
//! shut down" or "every weekday at 9, open Outlook and tell me my battery" need no phrase
//! patterns: the brain turns the sentence into a trigger and steps.

pub mod engine;
pub mod model;
pub mod probe;
pub mod schedule;
pub mod store;

pub use engine::{Engine, Needs, Snapshot};
pub use model::{Routine, RoutineFile, Step, Trigger};
pub use store::RoutineStore;
