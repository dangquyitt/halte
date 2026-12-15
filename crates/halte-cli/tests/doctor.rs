#![cfg(unix)]

use std::fs;
use std::os::unix::fs::symlink;
use std::process::Command;

#[test]
fn doctor_checks_path_and_storage_without_creating_profiles() -> std::io::Result<()> {
    let home = std::env::current_dir()?.join(format!("../../target/doctor-{}", std::process::id()));
    fs::create_dir_all(&home)?;
    let bin = env!("CARGO_BIN_EXE_halte");
    symlink(bin, home.join("halte"))?;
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
    assert!(!report.status.success(), "{report:?}");
    assert!(String::from_utf8_lossy(&report.stdout).contains("run halte setup"));
    assert!(String::from_utf8_lossy(&report.stdout).contains("ok\tcodex\t"));
    let all = run(&["doctor"])?;
    assert!(!all.status.success());
    assert!(String::from_utf8_lossy(&all.stdout).contains("error\tclaude"));
    assert_eq!(fs::read_dir(&home)?.count(), 2);
    let paths: serde_json::Value =
        serde_json::from_slice(&run(&["doctor", "--paths", "--json"])?.stdout)?;
    let result = run(&["doctor", "--json"])?;
    assert!(!result.status.success());
    let report: serde_json::Value = serde_json::from_slice(&result.stdout)?;
    assert_eq!(report["ok"], false);
    assert_eq!(report["paths"], paths);
    assert!(
        report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["ok"] == false)
    );
    let data = std::path::Path::new(paths["data"].as_str().expect("data path"));
    fs::create_dir_all(data)?;
    fs::write(data.join("accounts"), "not a directory")?;
    let report = run(&["doctor", "codex"])?;
    assert!(!report.status.success());
    assert!(String::from_utf8_lossy(&report.stdout).contains("error\tstorage"));
    fs::remove_dir_all(home)
}
