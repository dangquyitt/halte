#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn selection_preserves_existing_logins_and_rolls_back_identity_mismatch() {
    let root = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/promote-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for provider in ["codex", "claude"] {
        let path = root.join(provider);
        fs::write(&path, include_str!("fixtures/promotion.sh")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let run = |args: &[&str], ok: bool| {
        let output = Command::new(env!("CARGO_BIN_EXE_halte"))
            .env_clear()
            .env("HOME", &root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .env("EMAIL", "work@example.com")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            output.status.success(),
            ok,
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    let home = root.join(".codex");
    fs::create_dir_all(&home).unwrap();
    let file = home.join("auth.json");
    fs::write(&file, "existing@example.com").unwrap();
    run(&["auth", "login", "codex"], true);
    run(&["promote", "codex"], false);
    assert_eq!(fs::read_to_string(&file).unwrap(), "existing@example.com");
    fs::remove_file(&file).unwrap();
    fs::write(root.join("mismatch"), "").unwrap();
    run(&["use", "codex", "work@example.com"], false);
    assert!(!file.exists());
    assert_eq!(run(&["current", "codex"], true), "work@example.com");
    assert_eq!(run(&["codex"], true), "work@example.com");
    fs::remove_file(root.join("mismatch")).unwrap();
    run(&["use", "codex", "work@example.com"], true);
    assert_eq!(fs::read_to_string(file).unwrap(), "work@example.com");
    assert_eq!(run(&["current", "codex"], true), "native");
    assert_eq!(run(&["codex"], true), "work@example.com");
    assert!(!run(&["auth", "list", "codex"], true).contains("work@example.com"));
    assert!(run(&["auth", "list", "codex", "--signed-out"], true).contains("work@example.com"));
    run(&["auth", "login", "claude"], true);
    run(&["use", "claude", "work@example.com"], true);
    assert_eq!(run(&["claude"], true), "work@example.com");
    for provider in ["codex", "claude"] {
        let login = Command::new(env!("CARGO_BIN_EXE_halte"))
            .env_clear()
            .env("HOME", &root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .env("EMAIL", "other@example.com")
            .args(["auth", "login", provider])
            .output()
            .unwrap();
        assert!(login.status.success());
        if provider == "codex" {
            fs::write(root.join("check-pair"), "").unwrap();
            run(&["use", provider, "other@example.com"], false);
            fs::remove_file(root.join("check-pair")).unwrap();
            assert_eq!(
                fs::read_to_string(home.join("auth.json")).unwrap(),
                "work@example.com"
            );
            assert!(!root.join("serial").exists());
            assert!(root.join("native-other@example.com").exists());
            assert!(root.join("managed-work@example.com").exists());
        }
        for email in ["other@example.com", "work@example.com", "other@example.com"] {
            run(&["use", provider, email], true);
            let direct = Command::new(root.join(provider))
                .env_clear()
                .env("HOME", &root)
                .env("PATH", "/usr/bin:/bin")
                .output()
                .unwrap();
            assert!(direct.status.success());
            assert_eq!(direct.stdout, email.as_bytes());
            assert_eq!(run(&[provider], true), email);
            if provider == "codex" {
                // The first verified swap primes both homes. Subsequent swaps are local.
                assert!(!root.join("probed").exists());
                fs::write(root.join("watch"), "").unwrap();
            }
        }
    }
    // A login replaced outside Halte must force fresh identity checks.
    let replacement = home.join("replacement");
    fs::write(&replacement, "other@example.com").unwrap();
    fs::set_permissions(&replacement, fs::Permissions::from_mode(0o600)).unwrap();
    fs::rename(replacement, home.join("auth.json")).unwrap();
    run(&["use", "codex", "work@example.com"], true);
    assert!(root.join("probed").exists());
    assert_eq!(run(&["auth", "list", "codex"], true).lines().count(), 1);
    assert_eq!(
        run(&["auth", "list", "codex", "--signed-out"], true)
            .lines()
            .count(),
        1
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn first_codex_login_is_available_to_plain_codex_when_signed_out() {
    let root = std::env::current_dir()
        .unwrap()
        .join(format!("../../target/first-login-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let provider = root.join("codex");
    fs::write(&provider, include_str!("fixtures/promotion.sh")).unwrap();
    fs::set_permissions(&provider, fs::Permissions::from_mode(0o700)).unwrap();
    let run = |program: &std::path::Path, args: &[&str], email: &str| {
        let out = Command::new(program)
            .env_clear()
            .env("HOME", &root)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .env("EMAIL", email)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    };
    let halte = std::path::Path::new(env!("CARGO_BIN_EXE_halte"));
    for email in ["first@example.com", "second@example.com"] {
        run(halte, &["auth", "login", "codex"], email);
        assert_eq!(run(&provider, &[], ""), b"first@example.com");
        assert_eq!(run(halte, &["codex"], ""), b"first@example.com");
    }
    fs::remove_dir_all(root).unwrap();
}
