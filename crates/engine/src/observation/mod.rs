//! Read-only local observations, separate from remote checks and operation journals.
pub mod watch;

#[cfg(not(target_os = "android"))]
mod snapshot;
#[cfg(not(target_os = "android"))]
pub use snapshot::{Detail, HistoryWindow, Scope, Snapshot};
