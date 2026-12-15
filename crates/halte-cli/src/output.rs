//! Format account data for TSV and JSON output.

use halte_core::Profile;
use halte_core::accounts::LoginStatus;
use halte_core::provider::Provider;
use serde_json::json;
use std::io::{self, Write};

pub enum ListFormat {
    Tsv,
    TsvWithIds,
    Json,
}

pub fn profiles(
    out: &mut impl Write,
    rows: &[(Provider, Profile, Option<String>)],
    format: ListFormat,
) -> io::Result<()> {
    if matches!(format, ListFormat::Json) {
        let records: Vec<_> = rows
            .iter()
            .map(|(provider, p, group)| {
                json!({
                    "provider": provider.as_str(),
                    "email": p.email,
                    "id": p.id,
                    "is_default": p.is_default, "group":group
                })
            })
            .collect();
        return writeln!(out, "{}", serde_json::to_string(&records)?);
    }
    for (provider, profile, group) in rows {
        write!(out, "{provider}\t{}\t{}", profile.email, profile.is_default)?;
        if matches!(format, ListFormat::TsvWithIds) {
            write!(out, "\t{}", profile.id)?;
        }
        writeln!(out, "\t{}", group.as_deref().unwrap_or("Isolated"))?;
    }
    Ok(())
}

pub fn selected_email(profile: Option<&Profile>) -> &str {
    profile.map_or("unselected", |p| p.email.as_str())
}

pub fn status(
    out: &mut impl Write,
    rows: &[(Provider, Option<Profile>)],
    json: bool,
) -> io::Result<()> {
    if json {
        let records: Vec<_> = rows
            .iter()
            .map(|(provider, profile)| {
                json!({
                    "provider": provider.as_str(),
                    "email": profile.as_ref().map(|p| &p.email),
                    "id": profile.as_ref().map(|p| &p.id)
                })
            })
            .collect();
        return writeln!(out, "{}", serde_json::to_string(&records)?);
    }
    for (provider, profile) in rows {
        writeln!(out, "{provider}\t{}", selected_email(profile.as_ref()))?;
    }
    Ok(())
}

pub type StatusCheck = (Provider, io::Result<Option<(Profile, LoginStatus)>>);

pub fn live_status(out: &mut impl Write, checks: Vec<StatusCheck>, json: bool) -> io::Result<()> {
    let mut records = Vec::new();
    let mut failed = false;
    for (provider, result) in checks {
        let (profile, state) = match result {
            Ok(None) => (None, "unselected"),
            Ok(Some((profile, status))) => {
                failed |= status != LoginStatus::SignedIn;
                let state = match status {
                    LoginStatus::SignedIn => "signed_in",
                    LoginStatus::SignedOut => "signed_out",
                    LoginStatus::Mismatch => "mismatch",
                };
                (Some(profile), state)
            }
            Err(error) => {
                failed = true;
                writeln!(io::stderr().lock(), "error: {provider}: {error}")?;
                (None, "unavailable")
            }
        };
        if json {
            records.push(json!({
                "provider": provider.as_str(),
                "email": profile.as_ref().map(|p| &p.email),
                "id": profile.as_ref().map(|p| &p.id),
                "status": state
            }));
        } else {
            let email = profile.as_ref().map_or("-", |p| &p.email);
            writeln!(out, "{provider}\t{email}\t{state}")?;
        }
    }
    if json {
        writeln!(out, "{}", serde_json::to_string(&records)?)?;
    }
    if failed {
        return Err(io::Error::other(
            "check the affected profiles with 'halte auth list --ids'",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_ids_are_optional_in_tsv_and_always_present_in_json() -> io::Result<()> {
        let profile = Profile {
            id: "abc".into(),
            email: "me@example.com".into(),
            is_default: true,
        };
        let rows = [(Provider::Codex, profile, Some("work".into()))];
        let mut out = Vec::new();
        profiles(&mut out, &rows, ListFormat::Tsv)?;
        assert_eq!(out, b"codex\tme@example.com\ttrue\twork\n");

        out.clear();
        profiles(&mut out, &rows, ListFormat::TsvWithIds)?;
        assert_eq!(out, b"codex\tme@example.com\ttrue\tabc\twork\n");

        out.clear();
        profiles(&mut out, &rows, ListFormat::Json)?;
        let records: serde_json::Value = serde_json::from_slice(&out)?;
        assert_eq!(records[0]["id"], "abc");
        assert_eq!(records[0]["group"], "work");
        Ok(())
    }

    #[test]
    fn unselected_status_has_no_account_identifiers() -> io::Result<()> {
        let mut out = Vec::new();
        let rows = [(Provider::Claude, None)];
        status(&mut out, &rows, false)?;
        assert_eq!(out, b"claude\tunselected\n");
        out.clear();
        status(&mut out, &rows, true)?;
        let value: serde_json::Value = serde_json::from_slice(&out)?;
        assert_eq!(value, json!([{"provider":"claude","email":null,"id":null}]));
        Ok(())
    }
}
