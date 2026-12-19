#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LOGIN_VARIABLES: [&str; 12] = [
    "OPENAI_API_KEY",
    "OPENAI_IDENTITY_TOKEN_FILE",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_IDENTITY_TOKEN",
    "ANTHROPIC_IDENTITY_TOKEN_FILE",
    "ANTHROPIC_PROFILE",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
    "CLAUDE_CODE_USE_ANTHROPIC_AWS",
    "CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD",
    "CLAUDE_CODE_USE_GATEWAY",
    "CLAUDE_CODE_USE_MANTLE",
];

#[test]
fn isolated_subscription_logins() {
    let root = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/login-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    for provider in ["codex", "claude"] {
        let path = root.join(provider);
        fs::write(&path, include_str!("fixtures/provider.sh")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let run = |args: &[&str], email: &str, ok: bool| {
        let out = Command::new(env!("CARGO_BIN_EXE_halte"))
            .env_clear()
            .env("HOME", &root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .env("EMAIL", email)
            .envs(LOGIN_VARIABLES.map(|name| (name, "leaked-login")))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            out.status.success(),
            ok,
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!String::from_utf8_lossy(&out.stderr).contains("sensitive provider response"));
        if args.starts_with(&["auth", "logout"]) && ok {
            let diagnostics = String::from_utf8_lossy(&out.stderr);
            assert!(!diagnostics.contains("@example.com"));
            assert!(out.stdout.is_empty());
            if matches!(args, ["auth","logout","codex",id] if id.len()==32) {
                assert!(diagnostics.starts_with("info: default codex profile changed"));
            }
        }
        String::from_utf8(out.stdout).unwrap()
    };
    run(&["auth", "login", "codex"], "cancel", false);
    run(&["auth", "login", "claude"], "", false);
    assert!(run(&["auth", "list"], "", true).is_empty());
    run(&["auth", "login", "codex"], "a@example.com", true);
    run(&["auth", "login", "codex"], "b@example.com", true);
    run(&["auth", "login", "claude"], "a@example.com", true);
    assert_eq!(
        run(&["auth", "list"], "", true),
        "codex\ta@example.com\tfalse\tIsolated\ncodex\tb@example.com\ttrue\tIsolated\nclaude\ta@example.com\ttrue\tIsolated\n"
    );
    let saved: serde_json::Value =
        serde_json::from_str(&run(&["current", "codex", "--json"], "invalid", true)).unwrap();
    assert_eq!(saved[0]["email"], "b@example.com");
    assert!(saved[0]["id"].is_string());
    let _ = fs::remove_file(root.join("signin.log"));
    let sign_in = |args: &[&str], email: &str, ssh: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_halte"));
        command
            .env_clear()
            .env("HOME", &root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .env("EMAIL", email)
            .args(args);
        if ssh {
            command.env("SSH_CONNECTION", "10.0.0.2 50000 10.0.0.1 22");
        }
        let out = command.output().unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stderr).unwrap()
    };
    let codex_link = sign_in(
        &["auth", "login", "codex", "--link"],
        "link@example.com",
        false,
    );
    assert!(codex_link.contains("one-time code"), "{codex_link}");
    let claude_link = sign_in(
        &["auth", "login", "claude", "--link"],
        "link@example.com",
        false,
    );
    assert!(claude_link.contains("paste the code"), "{claude_link}");
    sign_in(&["auth", "login", "codex"], "ssh@example.com", true);
    sign_in(
        &["auth", "login", "claude", "--browser"],
        "ssh@example.com",
        true,
    );
    assert_eq!(
        fs::read_to_string(root.join("signin.log")).unwrap(),
        "login --device-auth|\nauth login --claudeai|true\nlogin --device-auth|\nauth login --claudeai|\n"
    );
    for (provider, email) in [
        ("codex", "link@example.com"),
        ("claude", "link@example.com"),
        ("codex", "ssh@example.com"),
        ("claude", "ssh@example.com"),
    ] {
        run(&["auth", "remove", provider, email, "--yes"], "", true);
    }
    fs::write(root.join("native-email"), "System@example.com").unwrap();
    for provider in ["codex", "claude"] {
        run(&["auth", "login", provider], "system@example.com", true);
        run(
            &["auth", "remove", provider, "system@example.com", "--yes"],
            "",
            true,
        );
        assert_eq!(
            fs::read_to_string(root.join("native-email")).unwrap(),
            "System@example.com"
        );
    }
    fs::remove_file(root.join("native-email")).unwrap();
    assert_eq!(run(&["auth", "list"], "", true).lines().count(), 3);
    run(&["use", "codex", "b@example.com"], "", true);
    run(&["use", "codex", "missing"], "", false);
    assert_eq!(run(&["codex"], "", true), "b@example.com");
    assert_eq!(run(&["claude"], "", true), "a@example.com");
    let status: serde_json::Value =
        serde_json::from_str(&run(&["auth", "status", "--json"], "", true)).unwrap();
    assert_eq!(status[0]["email"], "b@example.com");
    assert_eq!(status[1]["provider"], "claude");
    assert_eq!(status[0]["status"], "signed_in");
    assert_eq!(status[1]["status"], "signed_in");
    assert_eq!(
        run(&["current", "claude"], "invalid", true),
        "a@example.com\n"
    );
    for (scenario, expected) in [
        ("expired", "signed_out"),
        ("invalid", "unavailable"),
        ("mismatch", "mismatch"),
    ] {
        let report = run(&["auth", "status", "--json"], scenario, false);
        let rows: serde_json::Value = serde_json::from_str(&report).unwrap();
        assert_eq!(rows[1]["status"], expected);
        assert_eq!(
            rows[0]["status"],
            if scenario == "expired" {
                "signed_out"
            } else {
                "signed_in"
            }
        );
        assert!(!report.contains("other@example.com"));
        assert!(!report.contains("sensitive provider response"));
    }
    let list: serde_json::Value =
        serde_json::from_str(&run(&["auth", "list", "codex", "--json"], "", true)).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert_eq!(list[1]["is_default"], true);
    assert_eq!(list[1]["id"], status[0]["id"]);
    let paths: serde_json::Value =
        serde_json::from_str(&run(&["doctor", "--paths", "--json"], "", true)).unwrap();
    let accounts = std::path::Path::new(paths["data"].as_str().unwrap()).join("accounts");
    let before = run(&["auth", "list", "--json"], "", true);
    for provider in ["codex", "claude"] {
        let dir = accounts.join(provider);
        let count = fs::read_dir(&dir).unwrap().count();
        for email in ["a@example.com", "A@example.com"] {
            assert!(run(&["auth", "login", provider], email, false).is_empty());
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), count);
    }
    assert_eq!(run(&["auth", "list", "--json"], "", true), before);

    // Ambiguous email selectors require an explicit profile ID.
    let id = "0123456789abcdef0123456789abcdef";
    let duplicate = accounts.join("codex").join(id);
    fs::create_dir_all(duplicate.join("data")).unwrap();
    fs::write(duplicate.join("data/email"), "a@example.com").unwrap();
    fs::write(
        duplicate.join("account.json"),
        r#"{"email":"a@example.com"}"#,
    )
    .unwrap();
    assert!(run(&["auth", "list", "codex", "--ids"], "", true).contains(id));
    run(&["use", "codex", "a@example.com"], "", false);
    assert_eq!(run(&["codex"], "", true), "b@example.com");
    run(&["use", "codex", id], "", true);
    assert_eq!(run(&["codex"], "", true), "a@example.com");
    run(&["auth", "logout", "codex", "a@example.com"], "", false);
    run(&["auth", "logout", "codex", "missing"], "", false);
    assert!(!root.join("logout-path").exists());
    run(&["auth", "logout", "codex"], "reject", false);
    assert_eq!(run(&["codex"], "", true), "a@example.com");
    run(&["auth", "logout", "codex", id], "", true);
    let data = std::path::PathBuf::from(fs::read_to_string(root.join("logout-path")).unwrap());
    assert!(data.ends_with(format!("{id}/data")));
    assert!(data.join("session").exists());
    assert!(run(&["auth", "list", "--signed-out", "--ids"], "", true).contains(id));
    run(&["auth", "remove", "codex", id, "--yes"], "", false);
    run(
        &["auth", "remove", "codex", id, "--signed-out", "--yes"],
        "",
        true,
    );
    assert!(!data.exists());
    assert!(!run(&["auth", "list", "codex", "--ids"], "", true).contains(id));
    assert_eq!(run(&["codex"], "", true), "a@example.com");
    run(&["auth", "logout", "codex", "b@example.com"], "", true);
    assert_eq!(
        run(&["auth", "list", "codex"], "", true),
        "codex\ta@example.com\ttrue\tIsolated\n"
    );
    run(&["auth", "logout", "codex"], "", true);
    run(&["auth", "logout", "codex"], "", false);
    run(&["codex"], "", false);
    assert_eq!(run(&["claude"], "", true), "a@example.com");
    run(&["auth", "logout", "claude"], "", true);
    assert!(run(&["auth", "list"], "", true).is_empty());
    run(&["auth", "login", "codex"], "new@example.com", true);
    assert_eq!(run(&["codex"], "", true), "new@example.com");
    let remove = ["auth", "remove", "codex", "new@example.com"];
    run(&remove, "", false);
    run(
        &["auth", "remove", "codex", "../new@example.com", "--yes"],
        "",
        false,
    );
    assert_eq!(run(&["codex"], "", true), "new@example.com");
    run(&["auth", "login", "codex"], "second@example.com", true);
    run(
        &["auth", "remove", "codex", "new@example.com", "--yes"],
        "",
        true,
    );
    assert_eq!(run(&["current", "codex"], "", true), "second@example.com\n");
    run(
        &["auth", "remove", "codex", "second@example.com", "--yes"],
        "",
        true,
    );
    assert_eq!(run(&["current", "codex"], "", true), "unselected\n");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unfinished_logins_leave_nothing_behind() {
    let root = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/interrupt-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for provider in ["codex", "claude"] {
        fs::create_dir_all(&root).unwrap();
        let path = root.join(provider);
        fs::write(&path, include_str!("fixtures/provider.sh")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        let login = |email: &str| {
            Command::new(env!("CARGO_BIN_EXE_halte"))
                .env_clear()
                .env("HOME", &root)
                .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
                .env("EMAIL", email)
                .args(["auth", "login", provider])
                .process_group(0)
                .output()
                .unwrap()
        };
        let accounts = root.join(".halte/accounts").join(provider);
        let interrupted = login("interrupt");
        assert_eq!(interrupted.status.code(), Some(130), "{interrupted:?}");
        assert_eq!(fs::read_dir(&accounts).unwrap().count(), 0, "{provider}");

        let abandoned = accounts.join("a".repeat(32));
        fs::create_dir_all(abandoned.join("data")).unwrap();
        fs::write(abandoned.join("data/auth.json"), "secret").unwrap();
        let history = accounts.join("b".repeat(32));
        fs::create_dir_all(history.join("data/projects")).unwrap();
        let marked = accounts.join("c".repeat(32));
        fs::create_dir_all(marked.join("data")).unwrap();
        fs::write(marked.join(".legacy-home"), "").unwrap();
        assert!(login("a@example.com").status.success());
        assert!(!abandoned.exists(), "{provider}");
        assert!(history.exists() && marked.exists(), "{provider}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn launches_continue_while_another_sign_in_waits() {
    let root = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/waiting-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let path = root.join("codex");
    fs::write(&path, include_str!("fixtures/provider.sh")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    let halte = |args: &[&str], email: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_halte"));
        command
            .env_clear()
            .env("HOME", &root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .env("EMAIL", email)
            .args(args);
        command
    };
    let login = ["auth", "login", "codex"];
    assert!(
        halte(&login, "a@example.com")
            .output()
            .unwrap()
            .status
            .success()
    );

    let mut waiting = halte(&login, "slow@example.com")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !root.join("waiting").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let launched = halte(&["codex"], "").output().unwrap();
    let second = halte(&login, "b@example.com").output().unwrap();
    fs::write(root.join("release"), "").unwrap();
    assert!(waiting.wait().unwrap().success());

    assert_eq!(launched.stdout, b"a@example.com", "{launched:?}");
    assert!(!second.status.success());
    let message = String::from_utf8(second.stderr).unwrap();
    assert!(
        message.contains("another sign-in is in progress"),
        "{message}"
    );
    let current = halte(&["current", "codex"], "").output().unwrap();
    assert_eq!(current.stdout, b"slow@example.com\n");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn signing_in_again_keeps_the_history_group() {
    let root = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/relogin-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let path = root.join("claude");
    fs::write(&path, include_str!("fixtures/provider.sh")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    let run = |args: &[&str], email: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_halte"))
            .env_clear()
            .env("HOME", &root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .env("EMAIL", email)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    let login = ["auth", "login", "claude"];
    for email in ["a@example.com", "b@example.com", "c@example.com"] {
        run(&login, email);
    }
    run(&["group", "claude", "a@example.com", "work"], "");
    run(&["group", "claude", "b@example.com", "work"], "");
    for email in ["a@example.com", "b@example.com", "c@example.com"] {
        run(&["auth", "logout", "claude", email], "");
    }
    // An older sign-out in another group must not win over the latest one.
    run(&login, "a@example.com");
    run(&["group", "claude", "a@example.com", "home"], "");
    run(&["auth", "logout", "claude", "a@example.com"], "");

    let (_, note) = run(&login, "a@example.com");
    assert!(note.contains("rejoined history group home"), "{note}");
    let (_, note) = run(&login, "b@example.com");
    assert!(note.contains("rejoined history group work"), "{note}");
    let (_, note) = run(&login, "c@example.com");
    assert!(!note.contains("rejoined"), "{note}");
    let groups = run(&["group", "claude"], "").0;
    let active: Vec<_> = groups
        .lines()
        .filter(|line| !line.ends_with("signed-out"))
        .collect();
    assert_eq!(
        active,
        [
            "claude\tIsolated\tc@example.com\ttrue",
            "claude\thome\ta@example.com\tfalse",
            "claude\twork\tb@example.com\tfalse",
        ]
    );
    fs::remove_dir_all(root).unwrap();
}
