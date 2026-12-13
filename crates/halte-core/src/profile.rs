/// Local account metadata without provider credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Stable directory name. Older profiles may use the email as their ID.
    pub id: String,
    /// Email reported by the provider at login.
    pub email: String,
    /// Whether the profile was selected when its metadata was read.
    pub is_default: bool,
}

pub(super) fn valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !local.starts_with('.')
        && !domain.is_empty()
        && !domain.contains('@')
        && !email.contains(char::is_whitespace)
        && !email.contains(char::is_control)
}
