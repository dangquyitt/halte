use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_halte"))
        .env_clear()
        .env("PATH", "")
        .args(args)
        .output()
        .unwrap()
}

fn help(args: &[&str]) -> String {
    let output = cli(args);
    assert!(output.status.success(), "{args:?}: {:?}", output.stderr);
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn overview_and_command_help_are_consistent() {
    let overview = help(&[]);
    for flag in ["help", "-h", "--help"] {
        assert_eq!(help(&[flag]), overview);
    }
    for provider in ["codex", "claude"] {
        assert!(help(&["help", provider]).contains("[ARGS]"));
    }
    for group in ["auth", "group", "doctor", "use", "current", "usage"] {
        assert!(overview.contains(group));
        assert!(help(&[group, "--help"]).contains("Examples"));
    }
    for action in ["login", "logout", "list", "remove", "status"] {
        let page = help(&["help", "auth", action]);
        assert!(page.contains(&format!("halte auth {action}")));
        assert!(page.contains("Examples"));
        for flag in ["-h", "--help"] {
            assert_eq!(help(&["auth", action, flag]), page);
        }
    }
    for action in ["use", "current"] {
        let page = help(&["help", action]);
        assert!(page.contains(&format!("halte {action}")));
        assert_eq!(help(&[action, "--help"]), page);
    }
    assert!(help(&["--version"]).starts_with("halte "));
}

#[test]
fn invalid_help_and_missing_arguments_use_stderr() {
    for args in [
        &["help", "unknown"][..],
        &["use", "--global", "codex"],
        &["usage", "--week", "--month"],
        &["usage", "--today", "--month"],
        &["usage", "weekly", "--today", "--week"],
        &["use"],
        &["use", "codex"],
        &["use", "--native"],
        &["use", "codex", "--native"],
        &["quota", "--record"],
        &["quota", "codex", "--record"],
        &["--account"],
        &["--account", "a@example.com"],
        &["--account", "a@example.com", "current"],
        &["use", "codex", "--global", "--reset"],
        &["auth", "login"],
        &["use", "claude", "--reset", "--native"],
        &["use", "--global", "codex", "me@example.com", "--native"],
    ] {
        let output = cli(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("--help"));
    }
}

#[test]
fn retired_commands_are_rejected() {
    for args in [
        &["init"][..],
        &["uninstall"],
        &["uninstall-shims"],
        &["run", "codex"],
        &["shell", "zsh"],
        &["shims", "dir"],
        &["paths"],
        &["login", "codex", "--help"],
        &["logout", "--help"],
        &["list", "--help"],
        &["switch", "--help"],
        &["auth", "switch", "--help"],
        &["auth", "current", "--help"],
        &["config"],
        &["history"],
        &["auth", "status", "--local"],
        &["group", "codex", "--leave"],
        &["group", "codex", "a@example.com", "work", "--leave"],
        &["version"],
    ] {
        let output = cli(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn misplaced_commands_only_suggest_the_canonical_spelling() {
    for (args, expected) in [
        (vec!["login", "codex"], "halte auth login"),
        (vec!["switch", "codex"], "halte use"),
    ] {
        let output = cli(&args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
    }
}

#[test]
fn completion_scripts_include_new_commands() {
    for shell in ["zsh", "bash", "fish", "powershell", "elvish"] {
        let script = help(&["completion", shell]);
        assert!(
            script.contains("codex") && script.contains("claude"),
            "{shell}"
        );
        assert!(script.contains("doctor"), "{shell}");
        assert!(script.contains("remove"), "{shell}");
    }
}
