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
        let output = Command::new(env!("CARGO_BIN_EXE_mdk"))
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

    #[cfg(target_os = "macos")]
    let (config, data, state, cache) = {
        let app = home.join("Library/Application Support/com.modeldock.ModelDock");
        (
            app.clone(),
            app.clone(),
            app.join("state"),
            home.join("Library/Caches/com.modeldock.ModelDock"),
        )
    };
    #[cfg(target_os = "linux")]
    let (config, data, state, cache) = (
        home.join(".config/modeldock"),
        home.join("custom data/modeldock"),
        home.join(".local/state/modeldock"),
        home.join(".cache/modeldock"),
    );

    let paths = String::from_utf8(run(&["config"])).unwrap();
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
    let json: serde_json::Value = serde_json::from_slice(&run(&["config", "--json"])).unwrap();
    assert_eq!(json["data"], data.to_str().unwrap());
    assert_eq!(
        run(&["auth", "status", "codex", "--local"]),
        b"codex\tnative\n"
    );
    assert_eq!(run(&["auth", "list", "--json"]), b"[]\n");
    assert!(run(&["auth", "list"]).is_empty());
    assert!(!home.exists());
    run(&["use", "--global", "codex", "--native"]);
    let accounts = data.join("accounts");
    let active = state.join("active");
    for path in [&accounts, &active, &config, &cache] {
        assert_eq!(fs::metadata(path)?.permissions().mode() & 0o777, 0o700);
    }

    for provider in ["codex", "claude"] {
        fs::create_dir_all(accounts.join(provider).join("me@example.com"))?;
    }
    fs::write(active.join("codex"), "me@example.com")?;
    run(&["config"]);
    assert_eq!(
        run(&["auth", "list", "claude"]),
        b"claude\tme@example.com\tfalse\n"
    );
    assert_eq!(
        run(&["auth", "list"]),
        b"codex\tme@example.com\ttrue\nclaude\tme@example.com\tfalse\n"
    );
    // Hold the same advisory lock as a concurrent Codex login.
    let lock = fs::File::create(active.join("codex.lock"))?;
    lock.lock()?;
    let busy = Command::new(env!("CARGO_BIN_EXE_mdk"))
        .env_clear()
        .env("HOME", &home)
        .env("XDG_DATA_HOME", home.join("custom data"))
        .args(["use", "--global", "codex", "--native"])
        .output()?;
    assert_eq!(busy.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&busy.stderr).contains("update in progress"));
    assert_eq!(run(&["current", "codex"]), b"me@example.com\n");
    run(&["use", "--global", "claude", "--native"]);
    drop(lock);
    run(&["use", "--global", "codex", "--native"]);
    assert_eq!(run(&["current", "codex"]), b"native\n");
    fs::remove_dir_all(home)
}

#[test]
fn unknown_provider_is_a_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_mdk"))
        .args(["auth", "list", "unknown"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unsupported provider"));
}
