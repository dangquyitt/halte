//! Provider names shared by the CLI, account store and process launcher.

use std::fmt;
use std::str::FromStr;

/// A supported CLI and its stable name in the account store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    /// OpenAI Codex CLI.
    Codex,
    /// Anthropic Claude Code.
    Claude,
}

impl Provider {
    /// Supported providers in CLI display order.
    pub const ALL: [Self; 2] = [Self::Codex, Self::Claude];

    /// Environment variable that pins one profile in the current shell.
    pub fn terminal_key(self) -> &'static str {
        match self {
            Self::Codex => "MODELDOCK_CODEX_PROFILE",
            Self::Claude => "MODELDOCK_CLAUDE_PROFILE",
        }
    }

    /// Stable name used in paths and TSV output.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        }
    }
}

impl FromStr for Provider {
    type Err = &'static str;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|provider| provider.as_str() == input)
            .ok_or("unsupported provider (expected codex or claude)")
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
