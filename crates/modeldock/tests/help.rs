use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_modeldock"))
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
    for group in ["auth", "config", "shell", "run"] {
        assert!(overview.contains(group));
        assert!(help(&[group, "--help"]).contains("Examples"));
    }
    for action in ["login", "logout", "list", "switch", "current", "status"] {
        let page = help(&["help", "auth", action]);
        assert!(page.contains(&format!("modeldock auth {action}")));
        assert!(page.contains("Examples"));
        for flag in ["-h", "--help"] {
            assert_eq!(help(&["auth", action, flag]), page);
        }
        if action != "status" {
            assert_eq!(help(&["help", action]), page);
        }
    }
    assert_eq!(help(&["version"]), help(&["--version"]));
    assert_eq!(help(&["config"]), help(&["config", "paths"]));
    assert_eq!(
        help(&["logout", "codex", "--help"]),
        help(&["help", "logout"])
    );
}

#[test]
fn invalid_help_and_missing_arguments_use_stderr() {
    for args in [
        &["help", "unknown"][..],
        &["auth", "switch", "codex"],
        &["login"],
        &["auth", "switch", "codex", "me@example.com", "--native"],
    ] {
        let output = cli(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains("--help"));
    }
}

#[test]
fn retired_commands_are_rejected() {
    for command in ["init", "paths"] {
        let output = cli(&[command]);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn completion_scripts_include_new_commands() {
    for shell in ["zsh", "bash", "fish", "powershell", "elvish"] {
        let script = help(&["completion", shell]);
        assert!(script.contains("doctor"), "{shell}");
        assert!(script.contains("remove"), "{shell}");
    }
}
