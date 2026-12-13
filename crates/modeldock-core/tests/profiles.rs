use modeldock_core::{Profile, list_profiles};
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

    fs::create_dir_all(dir.join("z+work@example.com"))?;
    fs::create_dir(dir.join("a@example.com"))?;
    for ignored in [
        ".cache",
        "work",
        "@example.com",
        "bad@",
        "a@b@c",
        "a\tb@example.com",
    ] {
        fs::create_dir(dir.join(ignored))?;
    }
    assert!(list_profiles(&dir, &active)?.iter().all(|p| !p.is_default));

    fs::write(&active, "z+work@example.com\n")?;
    let profiles = list_profiles(&dir, &active)?;
    fs::remove_dir_all(dir)?;

    assert_eq!(
        profiles,
        vec![
            Profile {
                id: "a@example.com".into(),
                email: "a@example.com".into(),
                is_default: false
            },
            Profile {
                id: "z+work@example.com".into(),
                email: "z+work@example.com".into(),
                is_default: true
            },
        ]
    );
    Ok(())
}
