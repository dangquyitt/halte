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
    symlink(env!("CARGO_BIN_EXE_modeldock"), root.join("modeldock")).unwrap();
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
modeldock shims "$HOME/shims"
modeldock shims "$HOME/shims"
if modeldock shims "$HOME"; then exit 3; fi
printf '%s' 'cli_auth_credentials_store = "auto"' > "$HOME/.codex/config.toml"
for p in codex claude; do
    EMAIL=a@example.com modeldock login "$p"
    EMAIL=b@example.com modeldock login "$p"
    modeldock share "$p" on
    modeldock switch "$p" b@example.com
done
export EMAIL=ok
test "$(codex resume --last)" = "prior chat:b@example.com"
test "$(modeldock run claude --continue)" = "prior chat:b@example.com"
claude report 25
modeldock switch claude a@example.com
claude report 100
modeldock quota claude | grep -q '100% used'
modeldock auto claude on
test "$(EMAIL=mismatch claude --continue)" = "prior chat:a@example.com"
test "$(claude --continue)" = "prior chat:b@example.com"
modeldock switch codex a@example.com
modeldock quota codex --json | grep -q '"used":100'
modeldock auto codex on
test "$(EMAIL=expired codex)" = a@example.com
test "$(codex resume --last)" = "prior chat:b@example.com"
for p in codex claude; do
    test "$(modeldock current "$p")" = b@example.com
    modeldock auto "$p" off
    modeldock auth remove "$p" a@example.com --yes
    modeldock share "$p" off
done
test -f "$HOME/.codex/sessions/chat"
test -f "$HOME/.claude/projects/chat"
test "$(codex)" = b@example.com
test "$(codex config)" = 'cli_auth_credentials_store = "file"'
test "$(cat "$HOME/.codex/config.toml")" = 'cli_auth_credentials_store = "auto"'
test "$(claude)" = b@example.com
"#,
        ])
        .output()
        .unwrap();
    fs::remove_dir_all(root).unwrap();
    assert!(output.status.success(), "{output:?}");
}
