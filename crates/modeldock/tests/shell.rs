#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;

#[test]
fn zsh_launches_follow_switches_without_touching_the_parent_shell() {
    if !std::path::Path::new("/bin/zsh").exists() {
        return;
    }
    let home = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/shell test {}", std::process::id()));
    fs::create_dir_all(&home).unwrap();
    symlink(env!("CARGO_BIN_EXE_modeldock"), home.join("modeldock")).unwrap();
    for name in ["codex", "claude"] {
        let path = home.join(name);
        fs::write(
            &path,
            r#"#!/bin/sh
case "$0" in
  */codex) dir=$CODEX_HOME ;;
  */claude) dir=$CLAUDE_CONFIG_DIR ;;
esac
if [ -z "$dir" ]; then echo native; exit; fi
test -z "${OPENAI_API_KEY:-}${ANTHROPIC_API_KEY:-}" || exit 12
test "$EXAMPLE" = keep || exit 13
if [ "$1" = fail ]; then exit 37; fi
printf '%s' "$(cat "$dir/account")"
for arg in "$@"; do printf '|%s' "$arg"; done
echo
"#,
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let output = Command::new("/bin/zsh")
        .args([
            "-f",
            "-c",
            r#"
set -eu
eval "$(modeldock shell zsh)"
[[ "$(codex)" == native ]]
[[ "$MODELDOCK_ZSH_CODEX" == 1 && "$MODELDOCK_ZSH_CLAUDE" == 1 ]]
modeldock doctor | grep -q 'integration marker present'
data=$(modeldock config | awk -F '\t' '$1=="data" {print $2}')
for account in codex/one@example.com codex/two@example.com claude/one@example.com; do
    mkdir -p "$data/accounts/$account/data"
    echo "$account" > "$data/accounts/$account/data/account"
done
modeldock switch codex one@example.com
modeldock switch claude one@example.com
[[ "$(codex --help 'hello world' '*')" == 'codex/one@example.com|--help|hello world|*' ]]
/bin/zsh -fc 'modeldock auth switch codex two@example.com'
[[ "$(modeldock auth current codex)" == two@example.com ]]
[[ "$(codex)" == codex/two@example.com ]]
[[ "$(claude --version)" == 'claude/one@example.com|--version' ]]
if codex fail; then exit 11; else [[ $? == 37 ]]; fi
state=$(modeldock config | awk -F '\t' '$1=="state" {print $2}')
echo '../invalid@example.com' > "$state/active/codex"
if codex; then exit 14; fi
if modeldock switch codex missing@example.com; then exit 15; fi
[[ "$OPENAI_API_KEY" == ignore && -z "${CODEX_HOME:-}" ]]
modeldock switch codex --native
[[ "$(codex)" == native ]]
[[ "$(claude)" == claude/one@example.com ]]
"#,
        ])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", format!("{}:/bin:/usr/bin", home.display()))
        .env("OPENAI_API_KEY", "ignore")
        .env("ANTHROPIC_API_KEY", "ignore")
        .env("EXAMPLE", "keep")
        .output()
        .unwrap();
    fs::remove_dir_all(home).unwrap();
    assert!(output.status.success(), "{:?}", output);
}
