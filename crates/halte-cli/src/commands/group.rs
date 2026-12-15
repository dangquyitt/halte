//! Inspect and change the history shared by accounts of one provider.
use super::providers;
use crate::{look::Look, pretty};
use halte_core::{
    accounts::{Accounts, ProfileState},
    paths::AppPaths,
    provider::Provider,
};
use std::{
    collections::BTreeMap,
    io::{self, Write},
};

pub(super) fn manage(action: crate::cli::GroupAction, out: &mut impl Write) -> io::Result<()> {
    use crate::cli::GroupAction;
    let paths = AppPaths::discover()?;
    paths.ensure_directories()?;
    match action {
        GroupAction::Rename {
            provider,
            name,
            new_name,
        } => {
            Accounts::new(&paths, provider).rename_group(&name, &new_name)?;
            writeln!(out, "Renamed {provider} group {name} to {new_name}")
        }
        GroupAction::Delete {
            provider,
            name,
            yes,
        } => {
            Accounts::new(&paths, provider).delete_group(&name, || {
                if yes {
                    Ok(())
                } else {
                    crate::prompt::confirm_delete(&format!(
                        "Permanently delete {provider} group {name} and all its history? [y/N] "
                    ))
                }
            })?;
            writeln!(out, "Deleted {provider} group {name}")
        }
    }
}

pub(super) fn execute(
    filter: Option<Provider>,
    selector: Option<String>,
    name: Option<String>,
    leave: bool,
    look: Look,
    out: &mut impl Write,
) -> io::Result<()> {
    let paths = AppPaths::discover()?;
    if let (Some(provider), Some(selector)) = (filter, selector) {
        let accounts = Accounts::new(&paths, provider);
        if leave || name.is_some() {
            paths.ensure_directories()?;
            accounts.set_history_group(&selector, name.as_deref())?;
        }
        if leave {
            return writeln!(out, "isolated");
        }
        return match accounts.history_group(&selector)? {
            Some(group) => writeln!(out, "group {group}"),
            None => writeln!(out, "isolated"),
        };
    }
    for provider in providers(filter) {
        let accounts = Accounts::new(&paths, provider);
        let mut groups = BTreeMap::<Option<String>, Vec<_>>::new();
        for (profile, group) in accounts.profiles_with_groups(ProfileState::Active)? {
            groups.entry(group).or_default().push((profile, false));
        }
        for (profile, group) in accounts.profiles_with_groups(ProfileState::SignedOut)? {
            if group.is_some() {
                groups.entry(group).or_default().push((profile, true));
            }
        }
        for name in accounts.history_groups()?.into_keys() {
            groups.entry(Some(name)).or_default();
        }
        if groups.is_empty() && look.pretty {
            pretty::heading(out, look, provider, "no accounts")?;
        }
        for (name, members) in groups {
            let label = name.as_deref().unwrap_or("Isolated");
            if !look.pretty {
                if members.is_empty() {
                    writeln!(out, "{provider}\t{label}\t-\tfalse")?;
                }
                for (member, signed_out) in members {
                    writeln!(
                        out,
                        "{provider}\t{label}\t{}\t{}",
                        member.email,
                        if signed_out {
                            "signed-out"
                        } else if member.is_default {
                            "true"
                        } else {
                            "false"
                        }
                    )?;
                }
                continue;
            }
            let count = members.len();
            pretty::heading(
                out,
                look,
                provider,
                &format!(
                    "{label} · {count} account{}",
                    if count == 1 { "" } else { "s" }
                ),
            )?;
            let rows = members
                .into_iter()
                .map(|(p, signed_out)| pretty::TreeRow {
                    label: p.email,
                    selected: p.is_default,
                    tags: if signed_out {
                        vec!["signed out"]
                    } else {
                        vec![]
                    },
                    detail: None,
                })
                .collect::<Vec<_>>();
            pretty::tree(out, look, &rows)?;
        }
    }
    Ok(())
}
