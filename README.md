# Halte

Switch between work and personal accounts in the official Codex and Claude Code CLIs. Run `halte` to pick an account, or launch directly with your usual arguments.

```sh
halte codex resume --last
halte claude --remote-control
```

Press **Space** or run `halte use` to save the account for the next launch. With the shims on PATH, plain `codex` and `claude` follow the same selection. Running sessions keep their current accounts.

**Privacy on Unix** — Managed accounts have separate logins and **share local conversation history and selected settings** with the native CLI. Read [what gets shared](docs/storage.md#shared-history) before using work and personal accounts together.

## Install from source

Install [Rust and Cargo](https://rustup.rs/) 1.89 or newer. Put Cargo’s bin directory and either [Codex CLI](https://github.com/openai/codex) or [Claude Code](https://code.claude.com/docs/en/overview) on your PATH. Halte is developed primarily on macOS.

From the repository root, run

```sh
cargo install --locked --path crates/halte-cli
halte setup
```

Open a new terminal and run `halte doctor`. If you only use one provider, run `halte doctor codex` or `halte doctor claude`. Setup updates the shell startup file and detects your existing logins. [Setup and troubleshooting](docs/cli.md#shims).

To remove Halte, close sessions using its profiles and run `halte uninstall`. Confirming permanently deletes Halte’s managed accounts and private data. The original Codex and Claude installations and their home directories stay in place.

## Pick an account

`halte setup` detects existing Codex and Claude subscription logins. Open `halte` or run `halte auth list` to see them. With shims active, `codex login`, `claude auth login` and the shorthand `claude login` add a new account and select it for future launches. To add a different account, press **a** or run the login command for your provider and follow the browser prompts. After signing in from the picker, press **Enter** to launch the new account.

```sh
halte auth login codex
halte auth login claude
```

The first managed login becomes the Halte default unless you explicitly selected native mode. Open `halte` to switch accounts.

| In the picker | Action |
| --- | --- |
| ↑ / ↓ | Move between accounts |
| Tab / Shift+Tab or ← / → | Switch providers |
| Enter | Launch once with the highlighted account |
| Space | Save it as the default and stay in the picker |
| r / s | Refresh accounts and quota / toggle signed-out profiles |
| ? / q | Show shortcuts / quit |

## Switch from the command line

Use emails from `halte auth list`. Replace `codex` with `claude` to manage Claude Code.

```sh
halte use codex work@example.com
halte --account personal@example.com codex resume --last
halte current codex   # lists Codex accounts and marks the default
halte use codex --native
```

Place Halte options **before** the provider name. Everything after it goes to the provider. Use `halte help codex` for launcher help and `halte codex --help` for Codex help.

## Guides

- [CLI and keyboard reference](docs/cli.md) covers account management, scripting and troubleshooting.
- [Quota and automatic switching](docs/cli.md#quota-and-automatic-switching) explains how to check limits and opt in to switching.
- [Storage and privacy](docs/storage.md) covers `~/.halte`, the `HALTE_HOME` override, shared files and profile removal.
- [Development](docs/development.md) maps the Rust workspace and its tests.
