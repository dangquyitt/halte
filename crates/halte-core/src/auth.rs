//! Authentication and process handling for the installed provider CLIs.
mod claude;
pub(crate) mod claude_usage;
pub(crate) mod codex;
mod process;
pub(crate) use process::PROFILE_ENV;
