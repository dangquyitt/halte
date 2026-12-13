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
    symlink(env!("CARGO_BIN_EXE_mdk"), root.join("mdk")).unwrap();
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
mdk shims "$HOME/shims"
mdk shims "$HOME/shims"
if mdk shims "$HOME"; then exit 3; fi
printf '%s' 'cli_auth_credentials_store = "auto"' > "$HOME/.codex/config.toml"
for p in codex claude; do
    EMAIL=a@example.com mdk auth login "$p"
    EMAIL=b@example.com mdk auth login "$p"
    mdk use "$p" --global b@example.com
done
export EMAIL=ok
pin=$(mdk use codex a@example.com)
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
test "$(mdk run claude --continue)" = "prior chat:b@example.com"
(
    eval "$(mdk use codex a@example.com)"
    eval "$(mdk use claude a@example.com)"
    test "$(codex resume --last)" = "prior chat:a@example.com"
    test "$(claude --continue)" = "prior chat:a@example.com"
    mdk auth status | grep -q a@example.com
)
test "$(codex)" = b@example.com
test "$(claude)" = b@example.com
claude report 25
mdk use claude --global a@example.com
claude report 100
mdk quota claude | grep -q '100% used'
mdk auto claude on
test "$(EMAIL=mismatch claude --continue)" = "prior chat:a@example.com"
test "$(claude --continue)" = "prior chat:b@example.com"
mdk use codex --global a@example.com
mdk quota codex --json | grep -q '"used":100'
mdk auto codex on
(
    eval "$(mdk use codex a@example.com)"
    test "$(codex resume --last)" = "prior chat:a@example.com"
)
test "$(EMAIL=expired codex)" = a@example.com
test "$(codex resume --last)" = "prior chat:b@example.com"
for p in codex claude; do
    test "$(mdk current "$p")" = b@example.com
    mdk auto "$p" off
    mdk share "$p" on
    mdk auth remove "$p" a@example.com --yes
    mdk share "$p" off
done
test -f "$HOME/.codex/sessions/chat"
test -f "$HOME/.claude/projects/chat"
test "$(codex)" = b@example.com
test "$(codex config)" = 'cli_auth_credentials_store = "file"'
test "$(cat "$HOME/.codex/config.toml")" = 'cli_auth_credentials_store = "auto"'
test "$(claude)" = b@example.com
eval "$(mdk use claude b@example.com)"
mdk auth logout claude
if claude; then exit 4; fi
eval "$(mdk use claude --reset)"
test "$(mdk current claude)" = native
"#,
        ])
        .output()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(output.status.success(), "{output:?}");
}
