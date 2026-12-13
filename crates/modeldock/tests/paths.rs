#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::path::Path;
use std::process::Command;

#[test]
fn native_layout_and_profile_selection() -> std::io::Result<()> {
    let home = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("paths-test-{}", std::process::id()));
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_modeldock"))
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
    let json: serde_json::Value =
        serde_json::from_slice(&run(&["config", "paths", "--json"])).unwrap();
    assert_eq!(json["data"], data.to_str().unwrap());
    assert!(!home.exists());
    Ok(())
}
