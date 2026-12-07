//! Read-only local observations, separate from remote checks and operation journals.
pub mod watch;

#[cfg(not(all(target_os = "android", feature = "developer-scheduler")))]
mod snapshot;
#[cfg(not(all(target_os = "android", feature = "developer-scheduler")))]
pub use snapshot::{Detail, HistoryWindow, Scope, Snapshot};
