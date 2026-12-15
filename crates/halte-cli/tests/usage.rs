#![cfg(unix)]

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn claude(id: &str, day: &str) -> String {
    format!(
        r#"{{"timestamp":"{day}T00:00:00Z","requestId":"r","message":{{"id":"{id}","model":"claude-opus-5-5","usage":{{"input_tokens":1000000,"output_tokens":100000}}}}}}"#
    )
}

const CODEX: &str = r#"{"type":"turn_context","payload":{"model":"gpt-6.2-sol"}}
{"timestamp":"2020-01-01T00:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":200000,"cached_input_tokens":100000,"output_tokens":10000},"last_token_usage":{"input_tokens":200000,"cached_input_tokens":100000,"output_tokens":10000}}}}
"#;

#[test]
fn usage_covers_native_profile_and_group_history_once() {
    let home = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("usage-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let cache = home.join(".halte/cache");
    fs::create_dir_all(&cache).unwrap();
    let next_check = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3_600;
    fs::write(
        cache.join("prices.json"),
        format!(r#"{{"next_check":{next_check},"models":{{}}}}"#),
    )
    .unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_halte"))
            .env_clear()
            .env("HOME", &home)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output.stderr);
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(run(&["usage"]), "codex\t0\t0.00\nclaude\t0\t0.00\n");

    let accounts = home.join(".halte/accounts/claude");
    for (dir, id, day) in [
        (home.join(".claude/projects/app"), "native", "9999-01-01"),
        (
            accounts.join("a1/history/projects/app"),
            "isolated",
            "2020-01-01",
        ),
        (
            accounts.join("groups/work/projects/app"),
            "group",
            "2020-01-01",
        ),
    ] {
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.jsonl"), claude(id, day)).unwrap();
    }
    fs::create_dir_all(accounts.join("a1/data")).unwrap();
    symlink(
        accounts.join("groups/work/projects"),
        accounts.join("a1/data/projects"),
    )
    .unwrap();
    let sessions = home.join(".codex/sessions/2026/12/15");
    fs::create_dir_all(&sessions).unwrap();
    fs::write(sessions.join("rollout-a.jsonl"), CODEX).unwrap();

    assert_eq!(run(&["usage"]), "codex\t0\t0.00\nclaude\t1100000\t6.00\n");
    assert_eq!(
        run(&["usage", "--all"]),
        "codex\t210000\t0.31\nclaude\t3300000\t18.00\n"
    );
    let json: serde_json::Value =
        serde_json::from_str(&run(&["usage", "claude", "--all", "--json"])).unwrap();
    assert_eq!(json[0]["provider"], "claude");
    assert_eq!(json[0]["tokens"], 3_300_000);
    assert_eq!(json[0]["unpriced_tokens"], 0);
    assert_eq!(json.as_array().unwrap().len(), 1);
    fs::remove_dir_all(home).unwrap();
}
