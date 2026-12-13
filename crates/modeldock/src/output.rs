//! Format account data for TSV and JSON output.

use modeldock_core::Profile;
use modeldock_core::provider::Provider;
use serde_json::json;
use std::io::{self, Write};

pub enum ListFormat {
    Tsv,
    TsvWithIds,
    Json,
}

pub fn profiles(
    out: &mut impl Write,
    rows: &[(Provider, Profile)],
    format: ListFormat,
) -> io::Result<()> {
    if matches!(format, ListFormat::Json) {
        let records: Vec<_> = rows
            .iter()
            .map(|(provider, p)| {
                json!({
                    "provider": provider.as_str(),
                    "email": p.email,
                    "id": p.id,
                    "is_default": p.is_default
                })
            })
            .collect();
        return writeln!(out, "{}", serde_json::to_string(&records)?);
    }
    for (provider, profile) in rows {
        write!(out, "{provider}\t{}\t{}", profile.email, profile.is_default)?;
        if matches!(format, ListFormat::TsvWithIds) {
            write!(out, "\t{}", profile.id)?;
        }
        writeln!(out)?;
    }
    Ok(())
}

pub fn selected_email(profile: Option<&Profile>) -> &str {
    profile.map_or("native", |p| p.email.as_str())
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
        let rows = [(Provider::Codex, profile)];
        let mut out = Vec::new();
        profiles(&mut out, &rows, ListFormat::Tsv)?;
        assert_eq!(out, b"codex\tme@example.com\ttrue\n");

        out.clear();
        profiles(&mut out, &rows, ListFormat::TsvWithIds)?;
        assert_eq!(out, b"codex\tme@example.com\ttrue\tabc\n");

        out.clear();
        profiles(&mut out, &rows, ListFormat::Json)?;
        let records: serde_json::Value = serde_json::from_slice(&out)?;
        assert_eq!(records[0]["id"], "abc");
        Ok(())
    }
}
