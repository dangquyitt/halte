//! Render actionable errors and account change notices on stderr.

use halte_core::error::AccountError;
use halte_core::provider::Provider;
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
        AccountError::Duplicate => "select the existing profile with 'halte use <provider>'",
        AccountError::SystemLogin => {
            "use it without a profile through 'halte use <provider> --native'"
        }
        AccountError::Unknown => "run 'halte auth list' or 'halte auth list --signed-out'",
        AccountError::Ambiguous => "use the profile ID from 'halte auth list --ids'",
        AccountError::NoSelection => {
            "sign in with 'halte auth login <provider>' or select an existing profile"
        }
        AccountError::Unavailable | AccountError::MissingData => {
            "choose a profile with 'halte use <provider>'"
        }
    })
}

pub fn default_changed(provider: Provider) {
    let _ = writeln!(
        io::stderr().lock(),
        "info: default {provider} profile changed. \
         Run 'halte current {provider}' to check it"
    );
}

pub fn sign_in_link(provider: Provider, method: halte_core::accounts::SignIn) {
    if method != halte_core::accounts::SignIn::Link {
        return;
    }
    let steps = match provider {
        Provider::Codex => {
            "send the link and the one-time code below to the person signing in; \
             this finishes on its own once they approve"
        }
        Provider::Claude => {
            "send the link below to the person signing in, \
             then paste the code they get back after signing in"
        }
    };
    let _ = writeln!(io::stderr().lock(), "info: {steps}");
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
            "help: use the profile ID from 'halte auth list --ids'\n",
        );
        assert_eq!(out, expected.as_bytes());
        Ok(())
    }
}
