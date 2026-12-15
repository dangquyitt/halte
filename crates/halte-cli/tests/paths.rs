#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

#[test]
fn native_layout_and_profile_selection() -> std::io::Result<()> {
    let home = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("paths-test-{}", std::process::id()));
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_halte"))
            .env_clear()
            .env("HOME", &home)
            .env("XDG_DATA_HOME", home.join("custom data"))
            .env("XDG_STATE_HOME", "relative")
            .env("XDG_CACHE_HOME", "")
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        output.stdout
    };

    let data = home.join(".halte");
    let config = data.clone();
    let state = data.join("state");
    let cache = data.join("cache");

    let paths = String::from_utf8(run(&["doctor", "--paths"])).unwrap();
    for (key, path) in [
        ("config", &config),
        ("data", &data),
        ("state", &state),
        ("cache", &cache),
    ] {
        assert!(
            paths
                .lines()
                .any(|line| line == format!("{key}\t{}", path.display())),
            "{paths}"
        );
    }
    let json: serde_json::Value =
        serde_json::from_slice(&run(&["doctor", "--paths", "--json"])).unwrap();
    assert_eq!(json["data"], data.to_str().unwrap());
    assert_eq!(run(&["current", "codex"]), b"unselected\n");
    assert_eq!(run(&["auth", "list", "--json"]), b"[]\n");
    assert!(run(&["auth", "list"]).is_empty());
    assert!(!home.exists());
    run(&["auto", "codex", "off"]);
    fs::write(state.join("codex"), "--native")?;
    assert_eq!(run(&["current", "codex"]), b"unselected\n");
    let accounts = data.join("accounts");
    let active = state.clone();
    for path in [&accounts, &active, &config, &cache] {
        assert_eq!(fs::metadata(path)?.permissions().mode() & 0o777, 0o700);
    }

    let id = "0123456789abcdef0123456789abcdef";
    for provider in ["codex", "claude"] {
        let profile = accounts.join(provider).join(id);
        fs::create_dir_all(profile.join("data"))?;
        fs::write(
            profile.join("account.json"),
            r#"{"email":"me@example.com"}"#,
        )?;
    }
    fs::write(active.join("codex"), id)?;
    run(&["doctor", "--paths"]);
    assert_eq!(
        run(&["auth", "list", "claude"]),
        b"claude\tme@example.com\tfalse\tIsolated\n"
    );
    assert_eq!(
        run(&["auth", "list"]),
        b"codex\tme@example.com\ttrue\tIsolated\nclaude\tme@example.com\tfalse\tIsolated\n"
    );
    // Hold the same advisory lock as a concurrent Codex login.
    let lock = fs::File::create(active.join("codex.lock"))?;
    lock.lock()?;
    let busy = Command::new(env!("CARGO_BIN_EXE_halte"))
        .env_clear()
        .env("HOME", &home)
        .env("XDG_DATA_HOME", home.join("custom data"))
        .args(["use", "codex", "me@example.com"])
        .output()?;
    assert_eq!(busy.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&busy.stderr).contains("update in progress"));
    assert_eq!(run(&["current", "codex"]), b"me@example.com\n");
    run(&["use", "claude", "me@example.com"]);
    drop(lock);
    run(&["use", "codex", "me@example.com"]);
    assert_eq!(run(&["current", "codex"]), b"me@example.com\n");
    fs::remove_dir_all(home)
}

#[test]
fn unknown_provider_is_a_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_halte"))
        .args(["auth", "list", "unknown"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unsupported provider"));
}

#[test]
fn custom_home_and_auto_settings() -> std::io::Result<()> {
    let home = std::env::temp_dir().join(format!("halte-custom-{}", std::process::id()));
    fs::create_dir(&home)?;
    let root = home.join(".halte");
    let run = |args: &[&str], custom: &Path| {
        Command::new(env!("CARGO_BIN_EXE_halte"))
            .env_clear()
            .env("HOME", &home)
            .env("HALTE_HOME", custom)
            .args(args)
            .output()
            .unwrap()
    };
    let custom = home.join("another store");
    assert!(run(&["auto", "codex", "off"], &custom).status.success());
    assert!(custom.join("config.toml").exists());
    assert!(
        !run(&["doctor", "--paths"], Path::new("relative"))
            .status
            .success()
    );
    assert!(!root.exists());
    assert_eq!(
        fs::metadata(custom.join("config.toml"))?
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(run(&["auto", "codex"], &custom).stdout, b"codex\toff\n");
    assert!(run(&["auto", "claude", "on"], &custom).status.success());
    assert_eq!(run(&["auto", "claude"], &custom).stdout, b"claude\ton\n");
    assert_eq!(run(&["auto", "codex"], &custom).stdout, b"codex\toff\n");
    fs::remove_dir_all(home)
}
