use halte_core::{Profile, list_profiles};
use std::fs;
use std::io;
use std::path::Path;

#[test]
fn reads_profiles_without_touching_real_accounts() -> io::Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("test-profiles-{}", std::process::id()));
    let active = dir.join("selected");
    assert!(list_profiles(&dir, &active)?.is_empty());

    let work = "11111111111111111111111111111111";
    let personal = "22222222222222222222222222222222";
    for (id, email) in [(work, "z+work@example.com"), (personal, "a@example.com")] {
        let profile = dir.join(id);
        fs::create_dir_all(&profile)?;
        fs::write(
            profile.join("account.json"),
            serde_json::json!({"email": email}).to_string(),
        )?;
    }
    for ignored in [
        ".cache",
        "work",
        "other@example.com",
        "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz",
    ] {
        fs::create_dir(dir.join(ignored))?;
    }
    assert!(list_profiles(&dir, &active)?.iter().all(|p| !p.is_default));

    fs::write(&active, work)?;
    let profiles = list_profiles(&dir, &active)?;
    fs::remove_dir_all(dir)?;

    assert_eq!(
        profiles,
        vec![
            Profile {
                id: personal.into(),
                email: "a@example.com".into(),
                is_default: false
            },
            Profile {
                id: work.into(),
                email: "z+work@example.com".into(),
                is_default: true
            },
        ]
    );
    Ok(())
}
