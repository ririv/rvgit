//! Composable application services for Git repository monitoring.
//!
//! Android hosts can link this crate and use the in-process [`local`] APIs for repository
//! status, history, and diffs, and [`observation::watch`] for change events. Pass a
//! filesystem path accessible to the Android process.
//! Desktop application services, terminal launchers, and installation APIs are desktop-only.
//! The Git subprocess backend resolves an executable on the process PATH.
//! Hosts can set an absolute executable path with [`transport::Git::with_executable`].
pub mod ai;
pub mod cancel;
pub mod check;
pub mod commit_message;
pub mod composition;
#[cfg(not(target_os = "android"))]
pub mod desktop;
#[cfg(not(target_os = "android"))]
pub mod directories;
pub mod discovery;
pub mod domain;
pub mod editor;
pub mod executor;
pub mod git_environment;
pub mod local;
#[cfg(not(target_os = "android"))]
pub mod notify;
pub mod observation;
pub mod operations;
pub mod paths;
mod platform;
pub mod process;
pub mod scheduler;
#[cfg(not(target_os = "android"))]
pub mod service;
pub mod state;
pub mod tasks;
#[cfg(not(target_os = "android"))]
pub mod terminal;
pub mod transport;
pub mod workflow;

#[cfg(not(any(
    target_os = "android",
    target_os = "macos",
    target_os = "linux",
    windows
)))]
compile_error!("The engine supports Android, macOS, Linux, and Windows.");
