//! The server-side ViewModel (MVVM `ViewModel` + `Model` access layer).
//!
//! React (`View`) talks only to this crate over HTTP/SSE. This crate talks to
//! the `nginz-*` Model crates and to nothing else.

pub mod dto;
pub mod settings;
pub mod state;

mod http;

pub use http::router;
pub use settings::{Settings, SettingsError, SettingsStore, SharedSettingsStore};
pub use state::{AppState, CredentialStore, Published};
