//! Resume sessions from every member of a history group.
//!
//! Claude Code lists every transcript in the shared `projects/` folder but asks
//! before continuing a session another account started. Grouped launches set
//! `CLAUDE_CODE_DISABLE_ACCOUNT_DIALOG` and add `--allow-account-switch` to print
//! mode so the session continues in place.
//!
//! Codex hides sessions another account started from `codex resume` and `--last`,
//! but resumes any session named by ID. For grouped launches Halte lists the
//! group's sessions through the app server's `thread/list` request with
//! `currentAccountOnly: false` and passes the chosen ID to `codex resume`.
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// Environment that lets Claude Code continue another account's session without asking.
pub(crate) const CLAUDE_ACCOUNT_DIALOG: (&str, &str) = ("CLAUDE_CODE_DISABLE_ACCOUNT_DIALOG", "1");

const CLAUDE_ACCOUNT_SWITCH: &str = "--allow-account-switch";
const LATEST_CANDIDATES: u32 = 5;
const PICKER_SIZE: u32 = 50;

/// A resumable Codex session from a history group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// Thread ID accepted by `codex resume`.
    pub id: String,
    /// Session name, or the first line of its first prompt.
    pub title: String,
    /// Working directory the session started in.
    pub cwd: PathBuf,
    /// Last update as Unix seconds.
    pub updated_at: i64,
}

/// What a grouped `codex resume` asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CodexResume {
    pub pick: bool,
    pub all: bool,
    pub rest: Vec<OsString>,
}

/// Recognize `codex resume --last` and a bare `codex resume`.
///
/// Anything else, such as an explicit ID or headless sources, goes to Codex unchanged.
pub(crate) fn codex_request(args: &[OsString]) -> Option<CodexResume> {
    let (command, options) = args.split_first()?;
    if command != "resume" {
        return None;
    }
    let mut last = false;
    let mut all = false;
    let mut rest = Vec::new();
    for arg in options {
        match arg.to_str() {
            Some("--last") => last = true,
            Some("--all") => all = true,
            Some("--include-non-interactive" | "--") => return None,
            _ => rest.push(arg.clone()),
        }
    }
    match (last, rest.is_empty()) {
        (true, _) => Some(CodexResume {
            pick: false,
            all,
            rest,
        }),
        (false, true) => Some(CodexResume {
            pick: true,
            all,
            rest,
        }),
        (false, false) => None,
    }
}

/// Build `codex resume <id>` followed by the remaining arguments.
pub(crate) fn codex_resume_args(id: &str, rest: &[OsString]) -> Vec<OsString> {
    let mut args = vec![OsString::from("resume"), OsString::from(id)];
    args.extend(rest.iter().cloned());
    args
}

/// Add `--allow-account-switch` to print-mode resumes that lack it.
pub(crate) fn claude_args(args: &[OsString]) -> Vec<OsString> {
    let options = args.iter().take_while(|arg| *arg != "--");
    let mut print = false;
    let mut resume = false;
    for arg in options {
        match arg.to_str() {
            Some("-p" | "--print") => print = true,
            Some("-r" | "--resume" | "-c" | "--continue") => resume = true,
            Some(flag) if flag.starts_with("--resume=") => resume = true,
            Some(CLAUDE_ACCOUNT_SWITCH) => return args.to_vec(),
            _ => {}
        }
    }
    let mut out = Vec::with_capacity(args.len() + 1);
    if print && resume {
        out.push(OsString::from(CLAUDE_ACCOUNT_SWITCH));
    }
    out.extend(args.iter().cloned());
    out
}

fn cwd_filter(cwd: &Path) -> Vec<String> {
    let mut paths = vec![cwd.to_string_lossy().into_owned()];
    if let Ok(real) = cwd.canonicalize() {
        let real = real.to_string_lossy().into_owned();
        if !paths.contains(&real) {
            paths.push(real);
        }
    }
    paths
}

fn thread_params(cwd: Option<&Path>, limit: u32, state_db_only: bool) -> Value {
    let mut params = json!({
        "currentAccountOnly": false,
        "limit": limit,
        "sortKey": "updated_at",
        "modelProviders": [],
        "sourceKinds": ["cli", "vscode"],
        "archived": false,
        "useStateDbOnly": state_db_only,
    });
    if let Some(cwd) = cwd {
        params["cwd"] = json!(cwd_filter(cwd));
    }
    params
}

fn title(thread: &Value) -> String {
    let name = thread["name"].as_str().map(str::trim).unwrap_or_default();
    let text = if name.is_empty() {
        thread["preview"].as_str().unwrap_or_default()
    } else {
        name
    };
    text.lines().next().unwrap_or_default().trim().to_owned()
}

fn sessions_from(result: &Value) -> Vec<Session> {
    let Some(threads) = result["data"].as_array() else {
        return Vec::new();
    };
    threads
        .iter()
        .filter(|thread| {
            thread["path"]
                .as_str()
                .is_none_or(|path| Path::new(path).is_file())
        })
        .filter_map(|thread| {
            Some(Session {
                id: thread["id"]
                    .as_str()
                    .filter(|id| !id.is_empty())?
                    .to_owned(),
                title: title(thread),
                cwd: PathBuf::from(thread["cwd"].as_str().unwrap_or_default()),
                updated_at: thread["updatedAt"].as_i64().unwrap_or_default(),
            })
        })
        .collect()
}

/// List the group's interactive Codex sessions, newest first.
///
/// Reads the index first and scans transcripts only when the index has no match,
/// as `codex resume --last` does.
///
/// # Errors
///
/// The Codex app server could not start or rejected the request.
pub(crate) fn codex_sessions(
    data: &Path,
    group: &Path,
    cwd: Option<&Path>,
    limit: u32,
) -> io::Result<Vec<Session>> {
    let mut found = Vec::new();
    for state_db_only in [true, false] {
        let result =
            crate::auth::codex::list_threads(data, group, thread_params(cwd, limit, state_db_only));
        match result {
            Err(_) if state_db_only => continue,
            result => found = sessions_from(&result?),
        }
        if !found.is_empty() {
            break;
        }
    }
    Ok(found)
}

/// Turn a grouped `codex resume` into `codex resume <id>`.
///
/// `pick` chooses among the group's sessions for a bare `codex resume` and returns
/// None when the person cancels. Returns None to skip the launch.
///
/// # Errors
///
/// The picker failed.
pub(crate) fn codex_args(
    data: &Path,
    group: &Path,
    args: &[OsString],
    pick: impl FnOnce(&[Session], bool) -> io::Result<Option<String>>,
) -> io::Result<Option<Vec<OsString>>> {
    let Some(request) = codex_request(args) else {
        return Ok(Some(args.to_vec()));
    };
    let cwd = if request.all {
        None
    } else {
        std::env::current_dir().ok()
    };
    let limit = if request.pick {
        PICKER_SIZE
    } else {
        LATEST_CANDIDATES
    };
    let sessions = match codex_sessions(data, group, cwd.as_deref(), limit) {
        Ok(sessions) => sessions,
        Err(error) => {
            eprintln!("halte: {error}, using the Codex session list");
            return Ok(Some(args.to_vec()));
        }
    };
    if sessions.is_empty() {
        return Ok(Some(args.to_vec()));
    }
    let id = if request.pick {
        match pick(&sessions, request.all)? {
            Some(id) => id,
            None => return Ok(None),
        }
    } else {
        sessions[0].id.clone()
    };
    Ok(Some(codex_resume_args(&id, &request.rest)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    struct RequestCase {
        name: &'static str,
        input: &'static [&'static str],
        expected: Option<(bool, bool, &'static [&'static str])>,
    }

    #[test]
    fn codex_requests() {
        let cases = [
            RequestCase {
                name: "bare picker",
                input: &["resume"],
                expected: Some((true, false, &[])),
            },
            RequestCase {
                name: "picker across folders",
                input: &["resume", "--all"],
                expected: Some((true, true, &[])),
            },
            RequestCase {
                name: "latest",
                input: &["resume", "--last"],
                expected: Some((false, false, &[])),
            },
            RequestCase {
                name: "latest with a prompt",
                input: &["resume", "--last", "go on"],
                expected: Some((false, false, &["go on"])),
            },
            RequestCase {
                name: "latest anywhere",
                input: &["resume", "--last", "--all"],
                expected: Some((false, true, &[])),
            },
            RequestCase {
                name: "explicit id",
                input: &["resume", "019abc"],
                expected: None,
            },
            RequestCase {
                name: "headless sources",
                input: &["resume", "--last", "--include-non-interactive"],
                expected: None,
            },
            RequestCase {
                name: "separator",
                input: &["resume", "--", "--last"],
                expected: None,
            },
            RequestCase {
                name: "other command",
                input: &["exec", "--last"],
                expected: None,
            },
            RequestCase {
                name: "no command",
                input: &[],
                expected: None,
            },
        ];
        for case in cases {
            let expected = case.expected.map(|(pick, all, rest)| CodexResume {
                pick,
                all,
                rest: args(rest),
            });
            assert_eq!(codex_request(&args(case.input)), expected, "{}", case.name);
        }
    }

    #[test]
    fn codex_resume_keeps_the_remaining_arguments() {
        assert_eq!(
            codex_resume_args("019abc", &args(&["-m", "gpt", "go on"])),
            args(&["resume", "019abc", "-m", "gpt", "go on"])
        );
    }

    #[test]
    fn claude_print_resumes_allow_account_switch() {
        let cases: &[(&str, &[&str], &[&str])] = &[
            (
                "print resume",
                &["-p", "--resume", "abc", "hi"],
                &["--allow-account-switch", "-p", "--resume", "abc", "hi"],
            ),
            (
                "print continue",
                &["--print", "-c"],
                &["--allow-account-switch", "--print", "-c"],
            ),
            (
                "resume with equals",
                &["-p", "--resume=abc"],
                &["--allow-account-switch", "-p", "--resume=abc"],
            ),
            ("interactive resume", &["--resume"], &["--resume"]),
            ("print without resume", &["-p", "hi"], &["-p", "hi"]),
            (
                "already allowed",
                &["--allow-account-switch", "-p", "-c"],
                &["--allow-account-switch", "-p", "-c"],
            ),
            ("after separator", &["--", "-p", "-c"], &["--", "-p", "-c"]),
        ];
        for (name, input, expected) in cases {
            assert_eq!(claude_args(&args(input)), args(expected), "{name}");
        }
    }

    #[test]
    fn thread_params_match_codex_resume_without_the_account_filter() {
        let params = thread_params(Some(Path::new("/work/app")), 5, true);
        assert_eq!(params["currentAccountOnly"], false);
        assert_eq!(params["sortKey"], "updated_at");
        assert_eq!(params["sourceKinds"], json!(["cli", "vscode"]));
        assert_eq!(params["archived"], false);
        assert_eq!(params["useStateDbOnly"], true);
        assert_eq!(params["cwd"][0], "/work/app");
        assert!(thread_params(None, 5, false).get("cwd").is_none());
    }

    #[test]
    fn sessions_prefer_the_name_and_skip_missing_transcripts() {
        let result = json!({ "data": [
            { "id": "a", "name": "Named", "preview": "first prompt", "cwd": "/w", "updatedAt": 20 },
            { "id": "b", "name": null, "preview": "line one\nline two", "cwd": "/w", "updatedAt": 10 },
            { "id": "c", "preview": "gone", "path": "/nonexistent/rollout.jsonl", "updatedAt": 5 },
            { "id": "", "preview": "no id" },
        ]});
        let sessions = sessions_from(&result);
        assert_eq!(
            sessions,
            vec![
                Session {
                    id: "a".into(),
                    title: "Named".into(),
                    cwd: "/w".into(),
                    updated_at: 20
                },
                Session {
                    id: "b".into(),
                    title: "line one".into(),
                    cwd: "/w".into(),
                    updated_at: 10
                },
            ]
        );
    }
}
