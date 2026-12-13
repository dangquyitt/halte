use super::{claude, codex};
use crate::error::LaunchError;
use crate::provider::Provider;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Command;

impl Provider {
    /// Find the provider on PATH, skipping links back to this executable.
    pub fn executable(self) -> io::Result<std::path::PathBuf> {
        let exe = std::env::current_exe()?.canonicalize()?;
        let path = std::env::var_os("PATH")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "missing PATH"))?;
        let mut blocked = false;
        for dir in std::env::split_paths(&path) {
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
        for key in [
            "OPENAI_API_KEY",
            "OPENAI_BASE_URL",
            "CODEX_API_KEY",
            "CODEX_ACCESS_TOKEN",
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_BASE_URL",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_VERTEX",
            "CLAUDE_CODE_USE_FOUNDRY",
        ] {
            command.env_remove(key);
        }
        command.env(self.home_key(), data);
        // Keep authentication in the managed home even if the shared config selects a keyring.
        if self == Provider::Codex && data.join("config.toml").is_symlink() {
            command.args(["-c", r#"cli_auth_credentials_store="file""#]);
        }
        Ok(command)
    }

    // Authentication inherits the terminal. Only the identity query is captured.
    pub(super) fn authenticate(
        self,
        data: &Path,
        action: &str,
        args: &[&str],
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

    pub(crate) fn login(self, data: &Path, method: crate::accounts::SignIn) -> io::Result<String> {
        match self {
            Self::Codex => codex::login(data, method)?,
            Self::Claude => claude::login(data, method)?,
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

    pub(crate) fn login_local_claude(
        self,
        email: &str,
        cancelled: Option<&mut dyn FnMut() -> bool>,
    ) -> io::Result<()> {
        use std::{
            process::Stdio,
            time::{Duration, Instant},
        };
        let mut command = self.query_command(None)?;
        command.args(["auth", "login", "--claudeai", "--email", email]);
        let status = if let Some(cancelled) = cancelled {
            let mut child = command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            let deadline = Instant::now() + Duration::from_secs(120);
            loop {
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                let cancel = cancelled();
                if cancel || Instant::now() >= deadline {
                    let _ = child.kill();
                    child.wait()?;
                    return Err(io::Error::other(if cancel {
                        "Claude sign-in cancelled"
                    } else {
                        "Claude sign-in timed out"
                    }));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        } else {
            command.status()?
        };
        if !status.success() {
            return Err(io::Error::other("Claude sign-in did not complete"));
        }
        Ok(())
    }

    pub(crate) fn logout(self, data: Option<&Path>) -> io::Result<()> {
        let args: &[&str] = match self {
            Self::Codex => &["logout"],
            Self::Claude => &["auth", "logout"],
        };
        if let Some(data) = data {
            return self.authenticate(data, "logout", args, &[]);
        }
        // Match native_email's home even when Halte runs inside another profile.
        let status = self.query_command(None)?.args(args).status()?;
        if !status.success() {
            return Err(io::Error::other(format!("{self} logout failed ({status})")));
        }
        Ok(())
    }

    pub(crate) fn launch(self, data: Option<&Path>, args: &[OsString]) -> io::Result<()> {
        let mut cmd = self.command(data).map_err(LaunchError::wrap)?;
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
