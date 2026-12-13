//! Account failures that callers can distinguish from filesystem errors.
use std::error::Error;
use std::fmt;

/// Account-specific causes wrapped in [`std::io::Error`].
///
/// Use [`std::io::Error::get_ref`] and downcast the cause to distinguish
/// these cases from filesystem and process errors.
#[derive(Debug, PartialEq, Eq)]
pub enum AccountError {
    /// An active profile already has this email for the provider.
    Duplicate,
    /// The provider's own default login already uses this email.
    SystemLogin,
    /// No profile in the requested set matches the selector.
    Unknown,
    /// More than one profile matches the selector. Use a profile ID.
    Ambiguous,
    /// The operation requires a selected managed profile.
    NoSelection,
    /// The saved selection does not identify an active profile.
    Unavailable,
    /// The profile directory is missing or unsuitable for this operation.
    MissingData,
}

impl fmt::Display for AccountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Duplicate => "this account already has a profile",
            Self::SystemLogin => "this account is already the system login",
            Self::Unknown => "account not found",
            Self::Ambiguous => "multiple profiles match this account",
            Self::NoSelection => "no Halte profile selected",
            Self::Unavailable => "selected profile is unavailable",
            Self::MissingData => "profile data directory is missing or inaccessible",
        })
    }
}

impl Error for AccountError {}

impl From<AccountError> for std::io::Error {
    fn from(error: AccountError) -> Self {
        Self::other(error)
    }
}

/// Failure to locate or execute a provider, distinct from profile and storage errors.
#[derive(Debug)]
pub struct LaunchError(pub(crate) std::io::Error);

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Error for LaunchError {}

impl LaunchError {
    pub(crate) fn wrap(error: std::io::Error) -> std::io::Error {
        std::io::Error::new(error.kind(), Self(error))
    }
}
