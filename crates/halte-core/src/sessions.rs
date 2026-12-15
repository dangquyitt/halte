//! Allow resume within a managed Codex history group.
//!
//! Codex writes `"account_scoped":true` into the metadata line of new sessions and
//! then lists them in `/resume` only for the user who created them. Halte rewrites
//! the flag to `false` so group members see group sessions. The file is replaced
//! through a temporary copy, so a Codex process that still has the session open
//! keeps writing to the replaced file and those later entries are lost. Halte
//! remembers when it last scanned and reads only sessions that changed since.
use crate::accounts::Accounts;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const SCOPED: &[u8] = b"\"account_scoped\":true";
const SHARED: &[u8] = b"\"account_scoped\":false";
const MAX_METADATA: u64 = 8 * 1024 * 1024;
const MAX_DEPTH: usize = 4;

#[derive(Clone, Copy)]
struct Window {
    after: u64,
    until: u64,
}

impl Window {
    fn contains(self, modified: u64) -> bool {
        modified > self.after && modified <= self.until
    }
}

fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Accounts {
    /// Share the Codex sessions that changed since the last scan, then remember when
    /// this scan ran.
    #[cfg(unix)]
    pub(crate) fn share_codex_sessions(&self, home: &Path) {
        let marker = home.join(".halte-scan");
        let after: u64 = fs::read_to_string(&marker)
            .ok()
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(0);
        let until = unix_seconds(SystemTime::now());
        // Files written just after the previous launch can have the same second.
        share_all(
            home,
            Window {
                after: after.saturating_sub(1),
                until,
            },
        );
        let _ = crate::storage::save(&marker, &until.to_string());
    }
}

fn share_all(codex_home: &Path, window: Window) -> usize {
    ["sessions", "archived_sessions"]
        .iter()
        .map(|dir| share_tree(&codex_home.join(dir), MAX_DEPTH, window))
        .sum()
}

fn share_tree(dir: &Path, depth: usize, window: Window) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() && depth > 0 => share_tree(&entry.path(), depth - 1, window),
            Ok(kind) if kind.is_file() => {
                let changed = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|time| window.contains(unix_seconds(time)));
                usize::from(changed && unscope(&entry.path()).unwrap_or(false))
            }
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

    const ALL: Window = Window {
        after: 0,
        until: u64::MAX,
    };

    fn write_at(path: &Path, text: &str, modified: u64) {
        fs::write(path, text).unwrap();
        let time = UNIX_EPOCH + std::time::Duration::from_secs(modified);
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    #[test]
    fn only_sessions_changed_within_the_window_change() {
        let root = home("window");
        let scoped = format!("{}{TURN}", meta("\"account_scoped\":true,"));
        let dir = root.join("sessions/2026/12/13");
        let cases = [
            ("scanned before", 1_000, false),
            ("changed since the last scan", 1_500, true),
            ("at the end of the window", 2_000, true),
            ("changed during this scan", 2_001, false),
        ];
        for (name, modified, _) in cases {
            write_at(&dir.join(format!("{name}.jsonl")), &scoped, modified);
        }
        let window = Window {
            after: 1_000,
            until: 2_000,
        };
        assert_eq!(share_all(&root, window), 2);
        for (name, _, shared) in cases {
            let text = fs::read_to_string(dir.join(format!("{name}.jsonl"))).unwrap();
            assert_eq!(text.contains("\"account_scoped\":false"), shared, "{name}");
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn share_all_walks_sessions_and_archives_once() {
        let root = home("walk");
        let scoped = format!("{}{TURN}", meta("\"account_scoped\":true,"));
        fs::write(root.join("sessions/2026/12/13/a.jsonl"), &scoped).unwrap();
        fs::write(root.join("archived_sessions/b.jsonl"), &scoped).unwrap();
        fs::write(root.join("sessions/notes.txt"), &scoped).unwrap();
        assert_eq!(share_all(&root, ALL), 2);
        assert_eq!(share_all(&root, ALL), 0);
        assert_eq!(
            fs::read_to_string(root.join("sessions/notes.txt")).unwrap(),
            scoped
        );
        assert_eq!(share_all(&root.join("missing"), ALL), 0);
        fs::remove_dir_all(root).unwrap();
    }
}
