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
        .env(
            "PATH",
            format!("{}/shims:{}:/usr/bin:/bin", root.display(), root.display()),
        )
        .args([
            "-ec",
            r#"
halte shims "$HOME/shims"
halte shims "$HOME/shims"
if halte shims "$HOME"; then exit 3; fi
printf '%s' 'cli_auth_credentials_store = "auto"' > "$HOME/.codex/config.toml"
for p in codex claude; do
    EMAIL=a@example.com halte auth login "$p"
    EMAIL=b@example.com halte auth login "$p"
    halte use "$p" --global b@example.com
done
export EMAIL=ok
pin=$(halte use codex a@example.com)
(
    eval "$pin"
    codex resume --last > "$HOME/first"
) &
first=$!
codex resume --last > "$HOME/second"
wait "$first"
test "$(cat "$HOME/first")" = "prior chat:a@example.com"
test "$(cat "$HOME/second")" = "prior chat:b@example.com"
test "$(codex resume --last)" = "prior chat:b@example.com"
test "$(halte run claude --continue)" = "prior chat:b@example.com"
(
    eval "$(halte use codex a@example.com)"
    eval "$(halte use claude a@example.com)"
    test "$(codex resume --last)" = "prior chat:a@example.com"
    test "$(claude --continue)" = "prior chat:a@example.com"
    halte auth status | grep -q a@example.com
)
test "$(codex)" = b@example.com
test "$(claude)" = b@example.com
claude report 25
halte use claude --global a@example.com
claude report 100
halte quota claude | grep -q '100% used'
halte auto claude on
test "$(EMAIL=mismatch claude --continue)" = "prior chat:a@example.com"
test "$(claude --continue)" = "prior chat:b@example.com"
halte use codex --global a@example.com
halte quota codex --json | grep -q '"used":100'
data=$(halte config | awk -F '\t' '$1=="data" {print $2}')
find "$data/accounts/codex" -name quota.json | grep -q .
halte auto codex on
(
    eval "$(halte use codex a@example.com)"
    test "$(codex resume --last)" = "prior chat:a@example.com"
)
test "$(EMAIL=expired codex)" = a@example.com
test "$(codex resume --last)" = "prior chat:b@example.com"
for p in codex claude; do
    test "$(halte current "$p")" = b@example.com
    halte auto "$p" off
    halte auth remove "$p" a@example.com --yes
done
if halte share codex on; then exit 5; fi
test -f "$HOME/.codex/sessions/chat"
test -f "$HOME/.claude/projects/chat"
test "$(codex)" = b@example.com
test "$(codex config)" = 'cli_auth_credentials_store = "auto"'
test "$(cat "$HOME/.codex/config.toml")" = 'cli_auth_credentials_store = "auto"'
test "$(claude)" = b@example.com
eval "$(halte use claude b@example.com)"
halte auth logout claude
if claude; then exit 4; fi
eval "$(halte use claude --reset)"
test "$(halte current claude)" = native
"#,
        ])
        .output()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(output.status.success(), "{output:?}");
}
