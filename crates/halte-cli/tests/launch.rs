#![cfg(unix)]

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};

#[test]
fn direct_launch_preserves_the_unix_process_and_arguments() -> std::io::Result<()> {
    let home = std::env::temp_dir().join(format!("halte launch {}", std::process::id()));
    fs::create_dir(&home)?;
    let cli = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_halte"));
        command
            .env_clear()
            .env("HOME", &home)
            .env("PATH", &home)
            .current_dir(&home);
        command
    };
    for name in ["codex", "claude"] {
        let executable = home.join(name);
        let id = "a".repeat(32);
        let profile = home.join(".halte/accounts").join(name).join(&id);
        fs::create_dir_all(profile.join("data"))?;
        fs::create_dir_all(home.join(".halte/state"))?;
        fs::write(home.join(".halte/state/.halte-home"), "")?;
        fs::write(home.join(".halte/state").join(name), &id)?;
        fs::write(
            profile.join("account.json"),
            r#"{"email":"test@example.com"}"#,
        )?;
        let missing = cli().arg(name).output()?;
        assert_eq!(missing.status.code(), Some(127));
        assert!(missing.stdout.is_empty());
        fs::write(
            &executable,
            r#"#!/bin/sh
if [ "$1" = interrupt ]; then kill -INT $$; exit 9; fi
printf '%s' "$$" >&2
printf '%s\000' "$@"
/bin/cat
exit 37
"#,
        )?;
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o600))?;
        assert_eq!(cli().arg(name).output()?.status.code(), Some(126));
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700))?;
        for flag in [
            "--version",
            "--remote-control",
            "--resume",
            "help",
            "--account",
        ] {
            let forwarded = cli().args([name, flag]).stdin(Stdio::null()).output()?;
            assert_eq!(forwarded.stdout, format!("{flag}\0").as_bytes());
        }
        let literal = cli()
            .args([name, "--", "--help"])
            .stdin(Stdio::null())
            .output()?;
        assert_eq!(literal.stdout, b"--\0--help\0");
        let mut child = cli()
            .args([
                name,
                "--help",
                "--version",
                "--resume",
                "--remote-control",
                "--",
                "",
                "hello world",
                "*",
                "--account",
            ])
            .arg(OsStr::from_bytes(b"\xff"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pid = child.id();
        child.stdin.take().unwrap().write_all(b"binary\0input")?;
        let out = child.wait_with_output()?;
        assert_eq!(out.stderr, pid.to_string().as_bytes());
        assert_eq!(out.status.code(), Some(37));
        assert_eq!(out.stdout, b"--help\0--version\0--resume\0--remote-control\0--\0\0hello world\0*\0--account\0\xff\0binary\0input");
        assert_eq!(cli().args([name, "interrupt"]).status()?.signal(), Some(2));
    }
    fs::remove_dir_all(home)
}
