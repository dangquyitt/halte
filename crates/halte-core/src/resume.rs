//! Resume Codex sessions from every member of a history group.
//!
//! Claude Code needs no help: it lists every transcript in the shared
//! `projects/` folder and asks before continuing one another account started.
//!
//! Codex hides sessions another ChatGPT account started from `codex resume` and
//! `--last`, but resumes any session named by ID. For grouped launches Halte asks
//! the app server's `thread/list` for the group's sessions and for the ones Codex
//! itself would show. When Codex already sees them all, the command runs
//! unchanged. Otherwise Halte picks the session and runs `codex resume <id>`.
use serde_json::{Value, json};
use std::collections::HashSet;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

const LATEST_CANDIDATES: u32 = 5;
const PICKER_SIZE: u32 = 50;

/// `codex resume` options that take a value and leave the choice of session alone.
const CODEX_VALUE_OPTIONS: &[&str] = &[
    "-c",
    "--config",
    "--enable",
    "--disable",
    "-m",
    "--model",
    "-s",
    "--sandbox",
    "-a",
    "--ask-for-approval",
    "--add-dir",
];

/// `codex resume` flags that leave the choice of session alone.
const CODEX_FLAGS: &[&str] = &[
    "--strict-config",
    "--approve-for-me",
    "--dangerously-bypass-approvals-and-sandbox",
    "--dangerously-bypass-hook-trust",
    "--search",
    "--no-alt-screen",
    "--no-daemon",
];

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

/// What the person chose in the group's session picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Resume the session with this ID.
    Resume(String),
    /// Start a new session, as Esc does in the Codex picker.
    New,
    /// Run `codex resume` unchanged and show the Codex picker.
    Native,
    /// Quit without starting Codex, as Ctrl-C does in the Codex picker.
    Quit,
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
/// Options that change where sessions come from, such as `--remote`, `--cd`,
/// `--profile` or `--include-non-interactive`, an explicit session ID and any
/// option Halte does not know send the command to Codex unchanged.
pub(crate) fn codex_request(args: &[OsString]) -> Option<CodexResume> {
    let (command, options) = args.split_first()?;
    if command != "resume" {
        return None;
    }
    let mut last = false;
    let mut all = false;
    let mut prompts = 0;
    let mut rest = Vec::new();
    let mut options = options.iter();
    while let Some(arg) = options.next() {
        let text = arg.to_str()?;
        match text {
            "--last" => last = true,
            "--all" => all = true,
            _ if CODEX_FLAGS.contains(&text) => rest.push(arg.clone()),
            _ if CODEX_VALUE_OPTIONS.contains(&text) => {
                rest.push(arg.clone());
                rest.push(options.next()?.clone());
            }
            _ if text.split_once('=').is_some_and(|(name, _)| {
                name.starts_with("--") && CODEX_VALUE_OPTIONS.contains(&name)
            }) =>
            {
                rest.push(arg.clone());
            }
            _ if text.starts_with('-') => return None,
            _ => {
                prompts += 1;
                rest.push(arg.clone());
            }
        }
    }
    match (last, prompts) {
        (true, 0 | 1) => Some(CodexResume {
            pick: false,
            all,
            rest,
        }),
        (false, 0) => Some(CodexResume {
            pick: true,
            all,
            rest,
        }),
        _ => None,
    }
}

/// Build `codex resume <id>` followed by the remaining arguments.
pub(crate) fn codex_resume_args(id: &str, rest: &[OsString]) -> Vec<OsString> {
    let mut args = vec![OsString::from("resume"), OsString::from(id)];
    args.extend(rest.iter().cloned());
    args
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

fn thread_params(cwd: Option<&Path>, limit: u32, state_db_only: bool, own: bool) -> Value {
    let mut params = json!({
        "currentAccountOnly": own,
        "limit": limit,
        "sortKey": "updated_at",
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

/// The group's interactive Codex sessions, newest first, and the IDs Codex shows
/// without Halte.
#[derive(Debug, Default)]
struct Listing {
    sessions: Vec<Session>,
    own: HashSet<String>,
}

impl Listing {
    fn native_covers(&self, pick: bool) -> bool {
        if pick {
            self.sessions
                .iter()
                .all(|session| self.own.contains(&session.id))
        } else {
            self.sessions
                .first()
                .is_none_or(|latest| self.own.contains(&latest.id))
        }
    }
}

/// List the group's sessions and the account's own in one app server run.
///
/// Reads the index first and scans transcripts only when the index has no match,
/// as `codex resume --last` does.
///
/// # Errors
///
/// The Codex app server could not start or rejected the request.
fn codex_listing(data: &Path, group: &Path, cwd: Option<&Path>, limit: u32) -> io::Result<Listing> {
    let mut listing = Listing::default();
    for state_db_only in [true, false] {
        let params = vec![
            thread_params(cwd, limit, state_db_only, false),
            thread_params(cwd, limit, state_db_only, true),
        ];
        let results = match crate::auth::codex::list_threads(data, group, params) {
            Err(_) if state_db_only => continue,
            result => result?,
        };
        let [everyone, own] = results.as_slice() else {
            return Err(io::Error::other("could not list Codex sessions"));
        };
        listing = Listing {
            sessions: sessions_from(everyone),
            own: sessions_from(own)
                .into_iter()
                .map(|session| session.id)
                .collect(),
        };
        if !listing.sessions.is_empty() {
            break;
        }
    }
    Ok(listing)
}

/// Turn a grouped `codex resume` into `codex resume <id>`.
///
/// `pick` chooses among the group's sessions for a bare `codex resume`. Returns
/// None when the person quits without starting Codex. The command runs unchanged
/// when it is not a group resume, the list fails, or Codex already shows every
/// matching session.
///
/// # Errors
///
/// The picker failed.
pub(crate) fn codex_args(
    data: &Path,
    group: &Path,
    args: &[OsString],
    pick: impl FnOnce(&[Session], bool) -> io::Result<Choice>,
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
    let listing = match codex_listing(data, group, cwd.as_deref(), limit) {
        Ok(listing) => listing,
        Err(error) => {
            eprintln!("halte: {error}, running Codex unchanged");
            return Ok(Some(args.to_vec()));
        }
    };
    if listing.native_covers(request.pick) {
        return Ok(Some(args.to_vec()));
    }
    let choice = if request.pick {
        pick(&listing.sessions, request.all)?
    } else {
        Choice::Resume(listing.sessions[0].id.clone())
    };
    Ok(choice_args(&request, args, choice))
}

fn choice_args(request: &CodexResume, args: &[OsString], choice: Choice) -> Option<Vec<OsString>> {
    match choice {
        Choice::Resume(id) => Some(codex_resume_args(&id, &request.rest)),
        Choice::New => Some(request.rest.clone()),
        Choice::Native => Some(args.to_vec()),
        Choice::Quit => None,
    }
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
                name: "latest with a model",
                input: &["resume", "--last", "-m", "gpt-5"],
                expected: Some((false, false, &["-m", "gpt-5"])),
            },
            RequestCase {
                name: "picker with an inline config",
                input: &["resume", "--config=model=gpt-5"],
                expected: Some((true, false, &["--config=model=gpt-5"])),
            },
            RequestCase {
                name: "prompt before the flag",
                input: &["resume", "go on", "--last"],
                expected: Some((false, false, &["go on"])),
            },
            RequestCase {
                name: "remote server",
                input: &["resume", "--last", "--remote", "ws://host"],
                expected: None,
            },
            RequestCase {
                name: "other folder",
                input: &["resume", "--last", "-C", "/tmp"],
                expected: None,
            },
            RequestCase {
                name: "config profile",
                input: &["resume", "-p", "work"],
                expected: None,
            },
            RequestCase {
                name: "unknown option",
                input: &["resume", "--last", "--future"],
                expected: None,
            },
            RequestCase {
                name: "missing option value",
                input: &["resume", "--last", "-m"],
                expected: None,
            },
            RequestCase {
                name: "two prompts",
                input: &["resume", "--last", "a", "b"],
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
    fn picker_choices_map_to_codex_commands() {
        let request = CodexResume {
            pick: true,
            all: false,
            rest: args(&["-m", "gpt-5"]),
        };
        let original = args(&["resume", "-m", "gpt-5"]);
        let cases = [
            (
                "resume",
                Choice::Resume("t1".to_owned()),
                Some(args(&["resume", "t1", "-m", "gpt-5"])),
            ),
            ("new session", Choice::New, Some(args(&["-m", "gpt-5"]))),
            ("codex picker", Choice::Native, Some(original.clone())),
            ("quit", Choice::Quit, None),
        ];
        for (name, choice, expected) in cases {
            assert_eq!(choice_args(&request, &original, choice), expected, "{name}");
        }
    }

    #[test]
    fn halte_steps_in_only_for_sessions_codex_hides() {
        let session = |id: &str| Session {
            id: id.to_owned(),
            title: String::new(),
            cwd: PathBuf::new(),
            updated_at: 0,
        };
        let listing = |ids: &[&str], own: &[&str]| Listing {
            sessions: ids.iter().map(|id| session(id)).collect(),
            own: own.iter().map(|id| (*id).to_owned()).collect(),
        };
        let cases = [
            ("no sessions", listing(&[], &[]), true, true),
            (
                "latest is the account's own",
                listing(&["a", "b"], &["a"]),
                false,
                true,
            ),
            (
                "latest is another account's",
                listing(&["b", "a"], &["a"]),
                false,
                false,
            ),
            (
                "picker sees everything",
                listing(&["a", "c"], &["a", "c"]),
                true,
                true,
            ),
            (
                "picker misses one",
                listing(&["a", "b"], &["a"]),
                true,
                false,
            ),
        ];
        for (name, listing, pick, native) in cases {
            assert_eq!(listing.native_covers(pick), native, "{name}");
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
    fn thread_params_match_codex_resume_without_the_account_filter() {
        let params = thread_params(Some(Path::new("/work/app")), 5, true, false);
        assert_eq!(params["currentAccountOnly"], false);
        assert_eq!(
            thread_params(None, 5, true, true)["currentAccountOnly"],
            true
        );
        assert_eq!(params["sortKey"], "updated_at");
        assert_eq!(params["sourceKinds"], json!(["cli", "vscode"]));
        assert_eq!(params["archived"], false);
        assert_eq!(params["useStateDbOnly"], true);
        assert_eq!(params["cwd"][0], "/work/app");
        assert!(thread_params(None, 5, false, false).get("cwd").is_none());
        assert!(
            params.get("modelProviders").is_none(),
            "use the Codex default provider"
        );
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
