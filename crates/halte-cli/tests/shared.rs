#![cfg(unix)]
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    process::Command,
};

#[test]
fn shared_sessions_and_quota_switches() {
    let root = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/shared-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    symlink(env!("CARGO_BIN_EXE_halte"), root.join("halte")).unwrap();
    for (provider, history) in [("codex", "sessions"), ("claude", "projects")] {
        let path = root.join(provider);
        fs::write(&path, include_str!("fixtures/provider.sh")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        let dir = root.join(format!(".{provider}")).join(history);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("chat"), "prior chat:").unwrap();
    }
    let output = Command::new("/bin/sh")
        .env_clear()
        .env("HOME", &root)
        .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
        .args([
            "-ec",
            r#"
printf '%s' 'cli_auth_credentials_store = "auto"' > "$HOME/.codex/config.toml"
for p in codex claude; do
    EMAIL=a@example.com halte auth login "$p"
    EMAIL=b@example.com halte auth login "$p"
    halte use "$p" b@example.com
done
export EMAIL=ok
halte --account a@example.com codex resume --last > "$HOME/first" &
first=$!
halte codex resume --last > "$HOME/second"
wait "$first"
test "$(cat "$HOME/first")" = "prior chat:a@example.com"
test "$(cat "$HOME/second")" = "prior chat:b@example.com"
test "$(halte codex resume --last)" = "prior chat:b@example.com"
test "$(halte claude --continue)" = "prior chat:b@example.com"
test "$(halte --account a@example.com claude --continue)" = "prior chat:a@example.com"
mkdir -p "$HOME/.codex/sessions/2026/12/13"
session="$HOME/.codex/sessions/2026/12/13/rollout-a.jsonl"
printf '%s\n' '{"type":"session_meta","payload":{"id":"a","account_scoped":true,"creator_user_id":"user-a"}}' '{"type":"event"}' > "$session"
touch -t 202601010000 "$session"
rm -f "$(halte config | awk -F '\t' '$1=="state" {print $2}')/active/codex.sessions"
fresh_session="$HOME/.codex/sessions/2026/12/13/rollout-b.jsonl"
cp "$session" "$fresh_session"
test "$(halte codex)" = b@example.com
test "$(head -1 "$session")" = '{"type":"session_meta","payload":{"id":"a","account_scoped":false,"creator_user_id":"user-a"}}'
test "$(sed -n 2p "$session")" = '{"type":"event"}'
grep -q '"account_scoped":false' "$fresh_session"
test "$(halte claude)" = b@example.com
halte claude report 25
halte --account=a@example.com claude report 40 | grep -q '40% used'
halte quota claude | grep -q '25% used'
halte use claude a@example.com
halte claude report 100
halte quota claude | grep -q '100% used'
halte auto claude on
test "$(EMAIL=mismatch halte claude --continue)" = "prior chat:a@example.com"
test "$(halte claude --continue)" = "prior chat:b@example.com"
halte use codex a@example.com
halte quota codex --json | grep -q '"used":100'
data=$(halte config | awk -F '\t' '$1=="data" {print $2}')
find "$data/accounts/codex" -name quota.json | grep -q .
halte auto codex on
test "$(halte --account a@example.com codex resume --last)" = "prior chat:a@example.com"
test "$(EMAIL=expired halte codex)" = a@example.com
test "$(halte codex resume --last)" = "prior chat:b@example.com"
for p in codex claude; do
    test "$(halte current "$p")" = b@example.com
    halte auto "$p" off
    halte auth remove "$p" a@example.com --yes
done
if halte share codex on; then exit 5; fi
test -f "$HOME/.codex/sessions/chat"
test -f "$HOME/.claude/projects/chat"
test "$(halte codex)" = b@example.com
test "$(halte codex config)" = 'cli_auth_credentials_store = "auto"'
test "$(cat "$HOME/.codex/config.toml")" = 'cli_auth_credentials_store = "auto"'
test "$(halte claude)" = b@example.com
halte auth logout claude
if halte --account b@example.com claude; then exit 4; fi
test "$(halte current claude)" = native
"#,
        ])
        .output()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(output.status.success(), "{output:?}");
}
