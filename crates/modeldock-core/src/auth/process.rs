use super::{claude, codex};
use crate::provider::Provider;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Command;

impl Provider {
    pub(super) fn command(self, data: Option<&Path>) -> Command {
        let mut command = Command::new(self.as_str());
        let Some(data) = data else { return command };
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
        let key = match self {
            Provider::Codex => "CODEX_HOME",
            Provider::Claude => "CLAUDE_CONFIG_DIR",
        };
        command.env(key, data);
        command
    }

    // Authentication inherits the terminal. Only the identity query is captured.
    pub(super) fn authenticate(self, data: &Path, action: &str, args: &[&str]) -> io::Result<()> {
        let status = self
            .command(Some(data))
            .current_dir(data)
            .args(args)
            .status()
            .map_err(|e| io::Error::new(e.kind(), format!("could not launch {self}: {e}")))?;
        if !status.success() {
            return Err(io::Error::other(format!(
                "{self} {action} failed ({status})"
            )));
        }
        Ok(())
    }

    pub(crate) fn login(self, data: &Path) -> io::Result<String> {
        match self {
            Self::Codex => codex::login(data)?,
            Self::Claude => claude::login(data)?,
        }
        self.signed_in_email(data)?
            .ok_or_else(|| io::Error::other(format!("{self} is signed out")))
    }

    pub(crate) fn signed_in_email(self, data: &Path) -> io::Result<Option<String>> {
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
        self.authenticate(data, "logout", args)
    }

    pub(crate) fn launch(self, data: Option<&Path>, args: &[OsString]) -> io::Result<()> {
        let mut cmd = self.command(data);
        cmd.args(args);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let error = cmd.exec();
            Err(io::Error::new(
                error.kind(),
                format!("could not launch {self}: {error}"),
            ))
        }
        #[cfg(not(unix))]
        if cmd.status()?.success() {
            Ok(())
        } else {
            Err(io::Error::other("provider exited with an error"))
        }
    }
}
