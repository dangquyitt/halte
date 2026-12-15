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
printf '%s' '{"hooks":{}}' > "$HOME/.codex/hooks.json"
mkdir -p "$HOME/.claude/rules" "$HOME/.claude/hooks"
printf %s example > "$HOME/.claude/rules/style.md"
printf %s example > "$HOME/.claude/hooks/test.sh"
printf %s '{"mcpServers":{"demo":{"command":"demo"}},"oauthAccount":{"name":"native-only"}}' > "$HOME/.claude.json"
for email in a@example.com b@example.com; do
    codex_data=$(halte --account "$email" codex profile-root)
    claude_data=$(halte --account "$email" claude profile-root)
    test "$(cat "$codex_data/hooks.json")" = '{"hooks":{}}'
    test "$(cat "$claude_data/rules/style.md")" = example
    test "$(cat "$claude_data/hooks/test.sh")" = example
    grep -q '"demo"' "$claude_data/.claude.json"
    if grep -q 'native-only' "$claude_data/.claude.json"; then exit 9; fi
    test "$(cat "$claude_data/email")" = "$email"
done
printf '%s' '{"hooks":{"updated":[]}}' > "$HOME/.codex/hooks.json"
halte codex profile-root >/dev/null
grep -q 'updated' "$codex_data/hooks.json"
for p in codex claude; do
    folder=sessions
    if [ "$p" = claude ]; then folder=projects; fi
    test "$(halte group "$p" a@example.com)" = isolated
    private=$(halte --account a@example.com "$p" history-root)
    test "$private" != "$(halte "$p" history-root)"
    test ! -f "$private/$folder/chat"
    printf %s personal > "$private/$folder/chat"
    if halte group "$p" a@example.com ../bad; then exit 6; fi
    test "$(halte group "$p" a@example.com work)" = "group work"
    work=$(halte --account a@example.com "$p" history-root)
    test ! -f "$work/$folder/chat"
    printf %s 'prior chat:' > "$work/$folder/chat"
    halte group "$p" b@example.com work
    test "$work" = "$(halte "$p" history-root)"
    test "$(halte group "$p" | grep -c work)" = 2
    halte group | grep -q 'work.*a@example.com'
    halte auth list "$p" --json | grep -q '"group":"work"'

    if halte group delete "$p" work --yes; then exit 10; fi
    if halte group rename "$p" work ../bad; then exit 11; fi
    halte group rename "$p" work team
    test "$(halte group "$p" a@example.com)" = "group team"
    test "$(halte group "$p" b@example.com)" = "group team"
    test "$(cat "$(halte "$p" history-root)/$folder/chat")" = 'prior chat:'
    halte group "$p" a@example.com temp
    if halte group rename "$p" team temp; then exit 12; fi
    halte group "$p" a@example.com --leave
    if halte group delete "$p" temp </dev/null; then exit 13; fi
    halte group "$p" | grep -q temp
    halte group delete "$p" temp --yes
    if halte group "$p" | grep -q temp; then exit 14; fi
    halte group rename "$p" team work
    test "$(halte --account a@example.com "$p" history-root)" = "$private"
    test "$(cat "$private/$folder/chat")" = personal
    halte group "$p" a@example.com work
done
codex_group=$(halte codex history-root)
test "$codex_group" != "$(halte claude history-root)"
halte --account a@example.com codex resume --last > "$HOME/first" &
first=$!
halte codex resume --last > "$HOME/second"
wait "$first"
test "$(cat "$HOME/first")" = "prior chat:a@example.com"
test "$(cat "$HOME/second")" = "prior chat:b@example.com"
test "$(halte codex resume --last)" = "prior chat:b@example.com"
test "$(halte claude --continue)" = "prior chat:b@example.com"
test "$(halte --account a@example.com claude --continue)" = "prior chat:a@example.com"
mkdir -p "$codex_group/sessions/2026/12/13"
session="$codex_group/sessions/2026/12/13/rollout-a.jsonl"
printf '%s\n' '{"type":"session_meta","payload":{"id":"a","account_scoped":true,"creator_user_id":"user-a"}}' '{"type":"event"}' > "$session"
touch -t 202601010000 "$session"
rm -f "$codex_group/.halte-scan"
cp "$session" "$HOME/.codex/sessions/native.jsonl"
fresh_session="$codex_group/sessions/2026/12/13/rollout-b.jsonl"
cp "$session" "$fresh_session"
test "$(halte codex)" = b@example.com
grep -q '"account_scoped":true' "$HOME/.codex/sessions/native.jsonl"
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
data=$(halte doctor --paths | awk -F '\t' '$1=="data" {print $2}')
find "$data/cache/codex" -name "*.json" | grep -q .
halte auto codex on
halte group codex b@example.com other
test "$(halte codex resume --last)" = "prior chat:a@example.com"
halte group codex b@example.com work
halte group codex a@example.com --leave
test "$(halte codex resume --last)" = "personala@example.com"
halte group codex a@example.com work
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
if halte group delete claude work --yes; then exit 15; fi
id=$(halte auth list claude --signed-out --ids | cut -f4)
halte group claude "$id" --leave
halte group delete claude work --yes
if halte --account b@example.com claude; then exit 4; fi
test "$(halte current claude)" = unselected
if halte claude; then exit 8; fi
"#,
        ])
        .output()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(output.status.success(), "{output:?}");
}
