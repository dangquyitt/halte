//! Let every account on this machine resume every local Codex session.
//!
//! Codex writes `"account_scoped":true` into the metadata line of new sessions and
//! then lists them in `/resume` only for the user who created them. Halte rewrites
//! the flag to `false` so every account sees every session. The file is replaced
//! through a temporary copy, so a Codex process that still has the session open
//! keeps writing to the replaced file and those later entries are lost.
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;

const SCOPED: &[u8] = b"\"account_scoped\":true";
const SHARED: &[u8] = b"\"account_scoped\":false";
const MAX_METADATA: u64 = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 4;

/// Clear the account scope of every session under the Codex home and return how many changed.
///
/// Unreadable files and directories are skipped.
pub(crate) fn share_all(codex_home: &Path) -> usize {
    ["sessions", "archived_sessions"]
        .iter()
        .map(|dir| share_tree(&codex_home.join(dir), MAX_DEPTH))
        .sum()
}

fn share_tree(dir: &Path, depth: usize) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() && depth > 0 => share_tree(&entry.path(), depth - 1),
            Ok(kind) if kind.is_file() => usize::from(unscope(&entry.path()).unwrap_or(false)),
            _ => 0,
        })
        .sum()
}

fn find(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    haystack
        .windows(needle.len())
        .enumerate()
        .filter(|(_, window)| *window == needle)
        .map(|(index, _)| index)
        .collect()
}

fn unscope(path: &Path) -> io::Result<bool> {
    if path.extension().is_none_or(|ext| ext != "jsonl") {
        return Ok(false);
    }
    let mut reader = BufReader::new(File::open(path)?);
    let mut first = Vec::new();
    (&mut reader)
        .take(MAX_METADATA)
        .read_until(b'\n', &mut first)?;
    if first.last() != Some(&b'\n') {
        return Ok(false);
    }
    let [offset] = find(&first, SCOPED)[..] else {
        return Ok(false);
    };
    let Ok(metadata) = serde_json::from_slice::<Value>(&first) else {
        return Ok(false);
    };
    if metadata["type"] != "session_meta" || metadata["payload"]["account_scoped"] != true {
        return Ok(false);
    }
    let temporary = path.with_extension("jsonl.halte");
    let written = (|| {
        let mut copy = File::create_new(&temporary)?;
        copy.set_permissions(fs::metadata(path)?.permissions())?;
        copy.write_all(&first[..offset])?;
        copy.write_all(SHARED)?;
        copy.write_all(&first[offset + SCOPED.len()..])?;
        io::copy(&mut reader, &mut copy)?;
        copy.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written.map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn home(name: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("test-sessions-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("sessions/2026/12/13")).unwrap();
        fs::create_dir_all(root.join("archived_sessions")).unwrap();
        root
    }

    fn meta(scope: &str) -> String {
        format!(
            "{{\"timestamp\":\"t\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"x\",{scope}\"creator_user_id\":\"user-a\"}}}}\n"
        )
    }

    const TURN: &str =
        "{\"type\":\"response_item\",\"payload\":{\"text\":\"\\\"account_scoped\\\":true\"}}\n";

    #[test]
    fn only_scoped_session_metadata_changes() {
        let root = home("cases");
        let cases = [
            ("scoped", meta("\"account_scoped\":true,"), true),
            ("already shared", meta("\"account_scoped\":false,"), false),
            ("old session", meta(""), false),
            (
                "not metadata",
                "{\"type\":\"turn\",\"payload\":{\"account_scoped\":true}}\n".to_owned(),
                false,
            ),
            (
                "incomplete line",
                meta("\"account_scoped\":true,").trim_end().to_owned(),
                false,
            ),
        ];
        for (name, first, expected) in cases {
            let path = root
                .join("sessions/2026/12/13")
                .join(format!("{name}.jsonl"));
            let original = format!("{first}{TURN}");
            fs::write(&path, &original).unwrap();
            assert_eq!(unscope(&path).unwrap(), expected, "{name}");
            let expected_text = if expected {
                original.replacen("\"account_scoped\":true", "\"account_scoped\":false", 1)
            } else {
                original
            };
            assert_eq!(fs::read_to_string(&path).unwrap(), expected_text, "{name}");
        }
        assert!(!root.join("sessions/2026/12/13/scoped.jsonl.halte").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rewritten_sessions_keep_their_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let root = home("mode");
        let path = root.join("sessions/2026/12/13/a.jsonl");
        fs::write(&path, format!("{}{TURN}", meta("\"account_scoped\":true,"))).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(unscope(&path).unwrap());
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn share_all_walks_sessions_and_archives_once() {
        let root = home("walk");
        let scoped = format!("{}{TURN}", meta("\"account_scoped\":true,"));
        fs::write(root.join("sessions/2026/12/13/a.jsonl"), &scoped).unwrap();
        fs::write(root.join("archived_sessions/b.jsonl"), &scoped).unwrap();
        fs::write(root.join("sessions/notes.txt"), &scoped).unwrap();
        assert_eq!(share_all(&root), 2);
        assert_eq!(share_all(&root), 0);
        assert_eq!(
            fs::read_to_string(root.join("sessions/notes.txt")).unwrap(),
            scoped
        );
        assert_eq!(share_all(&root.join("missing")), 0);
        fs::remove_dir_all(root).unwrap();
    }
}
