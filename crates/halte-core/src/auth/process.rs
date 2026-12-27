use super::{claude, codex};
use crate::error::LaunchError;
use crate::provider::Provider;
use std::ffi::OsString;
use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::Command;

pub(crate) const PROFILE_ENV: &[&str] = &[
    "OPENAI_API_KEY",
    "OPENAI_BASE_URL",
    "OPENAI_FEDERATION_RULE_ID",
    "OPENAI_IDENTITY_TOKEN_FILE",
    "CODEX_API_KEY",
    "CODEX_ACCESS_TOKEN",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_FEDERATION_RULE_ID",
    "ANTHROPIC_IDENTITY_TOKEN",
    "ANTHROPIC_IDENTITY_TOKEN_FILE",
    "ANTHROPIC_PROFILE",
    "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR",
    "CLAUDE_CODE_USE_ANTHROPIC_AWS",
    "CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_GATEWAY",
    "CLAUDE_CODE_USE_MANTLE",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
];

impl Provider {
    /// Find the provider on PATH, skipping links back to this executable.
    pub fn executable(self) -> io::Result<std::path::PathBuf> {
        let exe = std::env::current_exe()?.canonicalize()?;
        let path = std::env::var_os("PATH")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing PATH"))?;
        // A development build must also skip shims pointing to an installed build.
        let shims = crate::paths::AppPaths::home()
            .ok()
            .map(|home| home.join("shims"));
        let mut blocked = false;
        for dir in std::env::split_paths(&path) {
            if shims.as_ref() == Some(&dir) {
                continue;
            }
            let candidate = dir.join(self.as_str());
            let meta = match candidate.metadata() {
                Ok(meta) => meta,
                Err(error) => {
                    blocked |= error.kind() == io::ErrorKind::PermissionDenied;
                    continue;
                }
            };
            if !meta.is_file() {
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if meta.permissions().mode() & 0o111 == 0 {
                    blocked = true;
                    continue;
                }
            }
            if candidate.canonicalize()? != exe {
                return std::path::absolute(candidate);
            }
        }
        if blocked {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{self} is not executable on PATH"),
            ));
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no original {self} executable on PATH"),
        ))
    }

    pub(super) fn command(self, data: Option<&Path>) -> io::Result<Command> {
        let mut command = Command::new(self.executable()?);
        let Some(data) = data else { return Ok(command) };
        // Do not let credentials or routing options from the parent override this profile.
        for key in PROFILE_ENV {
            command.env_remove(key);
        }
        command.env(self.home_key(), data);
        // Keep authentication in the managed home even if the shared config selects a keyring.
        if self == Provider::Codex && data.join("config.toml").is_file() {
            command.args(["-c", r#"cli_auth_credentials_store="file""#]);
        }
        Ok(command)
    }

    // Authentication inherits the terminal. Only the identity query is captured.
    pub(super) fn authenticate(
        self,
        data: &Path,
        action: &str,
        args: &[impl AsRef<std::ffi::OsStr>],
        env: &[(&str, &str)],
    ) -> io::Result<()> {
        let status = self
            .command(Some(data))?
            .current_dir(data)
            .args(args)
            .envs(env.iter().copied())
            .status()
            .map_err(|e| io::Error::new(e.kind(), format!("could not launch {self}: {e}")))?;
        if !status.success() {
            return Err(io::Error::other(format!(
                "{self} {action} failed ({status})"
            )));
        }
        Ok(())
    }

    pub(crate) fn login(
        self,
        data: &Path,
        method: crate::accounts::SignIn,
        claude_options: &[OsString],
    ) -> io::Result<String> {
        match self {
            Self::Codex => codex::login(data, method)?,
            Self::Claude => claude::login(data, method, claude_options)?,
        }
        self.signed_in_email(data)?
            .ok_or_else(|| io::Error::other(format!("{self} is signed out")))
    }

    pub(super) fn query_command(self, data: Option<&Path>) -> io::Result<Command> {
        let mut command = self.command(data)?;
        match data {
            Some(data) => {
                command.current_dir(data);
            }
            None => {
                command.env_remove(self.home_key());
            }
        }
        Ok(command)
    }

    fn home_key(self) -> &'static str {
        match self {
            Provider::Codex => "CODEX_HOME",
            Provider::Claude => "CLAUDE_CONFIG_DIR",
        }
    }

    pub(crate) fn signed_in_email(self, data: &Path) -> io::Result<Option<String>> {
        self.account_email(Some(data))
    }

    /// Ask the provider CLI which account its default home is signed in to.
    ///
    /// The provider's home variable is removed so a managed session still reports the
    /// original login.
    ///
    /// # Errors
    ///
    /// The CLI could not start, timed out or returned an unusable answer.
    pub fn native_email(self) -> io::Result<Option<String>> {
        self.account_email(None)
    }

    fn account_email(self, data: Option<&Path>) -> io::Result<Option<String>> {
        let account = match self {
            Self::Codex => codex::read_account(data)?,
            Self::Claude => claude::read_account(data)?,
        };
        let Some(account) = account else {
            return Ok(None);
        };
        let email = account["email"]
            .as_str()
            .filter(|email| crate::profile::valid_email(email))
            .ok_or_else(|| io::Error::other("provider did not return a usable email"))?;
        Ok(Some(email.to_owned()))
    }

    pub(crate) fn logout(self, data: &Path) -> io::Result<()> {
        let args: &[&str] = match self {
            Self::Codex => &["logout"],
            Self::Claude => &["auth", "logout"],
        };
        self.authenticate(data, "logout", args, &[])
    }

    pub(crate) fn launch(
        self,
        data: Option<&Path>,
        args: &[OsString],
        env: &[(&str, &str)],
    ) -> io::Result<()> {
        let mut cmd = self.command(data).map_err(LaunchError::wrap)?;
        cmd.envs(env.iter().copied());
        if let Some(data) = data {
            cmd.env("HALTE_PROFILE_DIR", data);
            if self == Provider::Codex && data.join("sessions").is_symlink() {
                cmd.env(
                    "CODEX_SQLITE_HOME",
                    data.join("sessions")
                        .read_link()?
                        .parent()
                        .ok_or_else(|| io::Error::other("invalid shared path"))?,
                );
            }
        }
        // The shared Codex daemon can retain the previous login across homes.
        // Keep explicit remote connections and provider management commands intact.
        if self == Provider::Codex && local_session(args) {
            cmd.arg("--no-daemon");
        }
        cmd.args(args);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let error = cmd.exec();
            Err(LaunchError::wrap(io::Error::new(
                error.kind(),
                format!("could not launch {self}: {error}"),
            )))
        }
        #[cfg(not(unix))]
        if cmd.status()?.success() {
            Ok(())
        } else {
            Err(io::Error::other("provider exited with an error"))
        }
    }
}

fn local_session(args: &[OsString]) -> bool {
    let Some(first) = args.first() else {
        return true;
    };
    if args.iter().take_while(|arg| *arg != "--").any(|arg| {
        arg == "--no-daemon" || arg == "--remote" || arg.to_string_lossy().starts_with("--remote=")
    }) {
        return false;
    }
    match first.to_str() {
        Some("resume" | "fork") => true,
        Some(
            "help" | "--help" | "-h" | "--version" | "-V" | "login" | "logout" | "app-server"
            | "remote-control" | "exec" | "e" | "doctor" | "mcp" | "completion" | "app" | "update"
            | "exec-server" | "agents" | "review" | "plugin" | "sandbox" | "debug" | "queue"
            | "archive" | "delete" | "migrate-rollouts" | "migrate-nfs-db" | "unarchive"
            | "features",
        ) => false,
        _ => io::stdin().is_terminal(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolate_local_codex_sessions_only() {
        let isolate =
            |args: &[&str]| local_session(&args.iter().map(OsString::from).collect::<Vec<_>>());
        assert!(isolate(&[]));
        assert!(isolate(&["resume", "--last"]));
        assert!(isolate(&["fork", "--", "--remote"]));
        assert!(!isolate(&["resume", "--no-daemon"]));
        assert!(!isolate(&["resume", "--remote", "ws://localhost"]));
        assert!(!isolate(&["fork", "--remote=ws://localhost"]));
        assert!(!isolate(&["app-server"]));
    }
}
