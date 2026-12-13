//! Render actionable errors and account change notices on stderr.

use modeldock_core::error::AccountError;
use modeldock_core::provider::Provider;
use std::io::{self, Write};

pub fn report_error(error: &io::Error) {
    let _ = write_error(&mut io::stderr().lock(), error);
}

fn write_error(out: &mut impl Write, error: &io::Error) -> io::Result<()> {
    writeln!(out, "error: {error}")?;
    if let Some(hint) = suggestion(error) {
        writeln!(out, "help: {hint}")?;
    }
    Ok(())
}

fn suggestion(error: &io::Error) -> Option<&'static str> {
    if error.kind() == io::ErrorKind::WouldBlock {
        return Some("retry after the current operation finishes");
    }
    let cause = error.get_ref()?.downcast_ref::<AccountError>()?;
    Some(match cause {
        AccountError::Duplicate => {
            "select the existing profile with 'modeldock auth switch <provider>'"
        }
        AccountError::Unknown => "run 'modeldock auth list' or 'modeldock auth list --signed-out'",
        AccountError::Ambiguous => "use the profile ID from 'modeldock auth list --ids'",
        AccountError::NoSelection => {
            "sign in with 'modeldock auth login <provider>' or select an existing profile"
        }
        AccountError::Unavailable | AccountError::MissingData => {
            "select another profile or run 'modeldock auth switch <provider> --native'"
        }
    })
}

pub fn default_changed(provider: Provider) {
    let _ = writeln!(
        io::stderr().lock(),
        "info: default {provider} profile changed. \
         Run 'modeldock auth current {provider}' to check it"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_selection_suggests_an_id() -> io::Result<()> {
        let mut out = Vec::new();
        write_error(&mut out, &AccountError::Ambiguous.into())?;
        let expected = concat!(
            "error: multiple profiles match this account\n",
            "help: use the profile ID from 'modeldock auth list --ids'\n",
        );
        assert_eq!(out, expected.as_bytes());
        Ok(())
    }
}
