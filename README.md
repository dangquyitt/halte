# Halte

Switch between work and personal accounts in the official Codex and Claude Code CLIs. Run `halte` to pick an account, or launch directly with your usual arguments.

```sh
halte codex resume --last
halte claude --remote-control
```

Press **Space** or run `halte use` to choose the account for both Halte and the original CLI. Codex moves file-backed logins between profiles. Claude may open a browser to sign in. Close running clients before switching. No shell setup is required.

**Privacy on Unix** — Managed accounts have separate logins and **share local conversation history and selected settings** with the native CLI. Read [what gets shared](docs/storage.md#shared-history) before using work and personal accounts together.

## Install from source

Install [Rust and Cargo](https://rustup.rs/) 1.89 or newer. Put Cargo’s bin directory and either [Codex CLI](https://github.com/openai/codex) or [Claude Code](https://code.claude.com/docs/en/overview) on your PATH. Halte is developed primarily on macOS.

From the repository root, run

```sh
cargo install --locked --path crates/halte-cli
halte --version
```

Run `halte doctor codex` or `halte doctor claude` to check your installation.

## Pick an account

If you already use the provider’s CLI, choose its email in `halte`. To add a different account, press **a** or run the login command for your provider and follow the browser prompts. After signing in from the picker, press **Enter** to launch the new account.

```sh
halte auth login codex
halte auth login claude
```

The first managed login becomes the Halte default unless you explicitly selected native mode. When the local Codex CLI confirms it is signed out, Halte also activates this first default there. Press **Space** to synchronize an existing account. Run `halte` to open the picker.

| In the picker | Action |
| --- | --- |
| ↑ / ↓ | Move between accounts |
| Tab / Shift+Tab or ← / → | Switch providers |
| Enter | Launch once with the highlighted account |
| Space | Save it as the default and stay in the picker |
| r / s | Refresh accounts and quota / toggle signed-out profiles |
| ? / q | Show shortcuts / quit |

If Codex is signed out and Halte already has a saved Codex default, open `halte`. The picker [synchronizes the login automatically](docs/cli.md#automatic-login-sync).

## Switch from the command line

Use emails from `halte auth list`. Replace `codex` with `claude` to manage Claude Code.

```sh
halte use codex work@example.com
halte --account personal@example.com codex resume --last
halte current codex   # native after a successful switch
halte use codex --native
```

Place Halte options **before** the provider name. Everything after it goes to the provider. Use `halte help codex` for launcher help and `halte codex --help` for Codex help.

## Guides

- [CLI and keyboard reference](docs/cli.md) covers account management, scripting and troubleshooting.
- [Quota and automatic switching](docs/cli.md#quota-and-automatic-switching) explains how to check limits and opt in to switching.
- [Storage and privacy](docs/storage.md) describes credentials, shared files and profile removal.
- [Development](docs/development.md) maps the Rust workspace and its tests.
