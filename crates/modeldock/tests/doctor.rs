#![cfg(unix)]

use std::fs;
use std::os::unix::fs::symlink;
use std::process::Command;

#[test]
fn doctor_checks_path_and_storage_without_creating_profiles() -> std::io::Result<()> {
    let home = std::env::current_dir()?.join(format!("../../target/doctor-{}", std::process::id()));
    fs::create_dir_all(&home)?;
    let bin = env!("CARGO_BIN_EXE_modeldock");
    symlink(bin, home.join("modeldock"))?;
    symlink("/bin/sh", home.join("codex"))?;
    let run = |args: &[&str]| {
        Command::new(bin)
            .env_clear()
            .env("HOME", &home)
            .env("PATH", &home)
            .args(args)
            .output()
    };
    let report = run(&["doctor", "codex"])?;
    assert!(report.status.success(), "{report:?}");
    assert!(String::from_utf8_lossy(&report.stdout).contains("warn\tcodex zsh"));
    let all = run(&["doctor"])?;
    assert!(!all.status.success());
    assert!(String::from_utf8_lossy(&all.stdout).contains("error\tclaude"));
    assert_eq!(fs::read_dir(&home)?.count(), 2);
    let paths: serde_json::Value =
        serde_json::from_slice(&run(&["config", "paths", "--json"])?.stdout)?;
    let data = std::path::Path::new(paths["data"].as_str().expect("data path"));
    fs::create_dir_all(data)?;
    fs::write(data.join("accounts"), "not a directory")?;
    let report = run(&["doctor", "codex"])?;
    assert!(!report.status.success());
    assert!(String::from_utf8_lossy(&report.stdout).contains("error\tstorage"));
    fs::remove_dir_all(home)
}
