//! Manage separate Codex and Claude Code profiles on the local machine.
//!
//! Use [`accounts::Accounts`] to inspect one provider at a time. Local reads do not
//! create directories. Before changing a selection or signing in, call
//! [`paths::AppPaths::ensure_directories`].
//!
//! # Examples
//!
//! Parse the same provider names the CLI accepts.
//!
//! ```
//! use halte_core::provider::Provider;
//!
//! let provider = "codex".parse::<Provider>()?;
//! assert_eq!(provider, Provider::Codex);
//! assert_eq!(provider.as_str(), "codex");
//! # Ok::<(), &'static str>(())
//! ```

#![warn(missing_docs)]

pub mod accounts;
mod auth;
pub mod error;
mod history;
#[cfg(unix)]
mod inherit;
#[cfg(unix)]
mod interrupt;
pub mod overview;
pub mod paths;
mod pricing;
mod profile;
pub mod provider;
pub mod quota;
pub mod resume;
mod settings;
mod shared;
mod storage;
mod store;
pub mod usage;

pub use accounts::{Profile, list_profiles};
