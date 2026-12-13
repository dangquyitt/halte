<h1 align="center">Halte</h1>

<p align="center">
  Switch between Codex and Claude Code accounts from your terminal.
</p>

<p align="center">
  <img alt="Rust 2024 edition" src="https://img.shields.io/badge/Rust-2024-d26932">
  <img alt="Shell integration for zsh" src="https://img.shields.io/badge/shell-zsh-3868a6">
</p>

<p align="center">
  <a href="#getting-started"><strong>Get started</strong></a> ·
  <a href="docs/cli.md">CLI reference</a> ·
  <a href="docs/development.md">Explore the Rust code</a> ·
  <a href="#development">Development</a>
</p>

<p align="center">
  <img alt="The halte interactive screen with Codex and Claude Code accounts side by side, the one in use for each provider and its quota" src="docs/images/halte-tui.png" width="880">
</p>

## About the project

Halte keeps your work and personal logins separate. Sign in once per account, choose a profile, then run the same `codex` or `claude` command you use today. Each provider has its own selection.

<p align="center">
  <img alt="Terminal session: halte current codex prints alex@example.com, halte use codex --global switches to sam@example.com, halte current shows each provider's accounts as a tree with the one in use marked, and halte quota draws usage bars with reset times" src="docs/images/halte-cli.png" width="640">
</p>

**Switches apply to the next launch** in integrated terminals that follow the default. Use [`halte use`](docs/cli.md#per-terminal-accounts) to pin a different account in one terminal. Running sessions keep their original account. Halte is under active development with macOS and zsh as the primary environment.

## Getting started

### Prerequisites

- [Rust and Cargo](https://rustup.rs/) 1.89 or newer
- [Codex CLI](https://github.com/openai/codex) or [Claude Code](https://code.claude.com/docs/en/overview) on your PATH
- zsh integration or [PATH launchers](docs/cli.md#launch-without-zsh) for switching through the original CLI commands

### Installation

From the root of a local checkout, install the CLI and enable the shell functions in the current terminal.

```zsh
cargo install --locked --path crates/halte-cli
export PATH="$HOME/.cargo/bin:$PATH"
eval "$(halte shell zsh)"
halte doctor codex
```

For Claude Code, run `halte doctor claude` instead. To enable switching in new terminals, add the `eval` line to `~/.zshrc` after configuring PATH. To try the CLI without installing it, see the [local build instructions](docs/cli.md#use-the-installed-clis-from-zsh).

## Usage

### Add two accounts and choose one

```zsh
halte auth login codex
halte auth login codex
halte auth list codex
halte use codex --global work@example.com
codex
```

Choose a different account in the browser on the second login. Halte rejects a second active profile with the same provider and email. `halte use codex <email>` pins this terminal and `halte use codex --global <email>` sets the global default.

Prefer to pick from a list? Run `halte` for the [interactive screen](docs/cli.md#interactive-screen), or leave out the account, as in `halte use codex`, to open it on that choice.

### Inspect or restore a selection

| Goal | Command |
| --- | --- |
| Check the identity reported by each managed CLI | `halte auth status` |
| Read local selections without starting providers | `halte auth status --local --json` |
| Choose a Claude Code account | `halte use claude --global work@example.com` |
| Pin this zsh terminal to a Codex profile | `halte use codex work@example.com` |
| Follow the global selection again | `halte use codex --reset` |
| Restore the original Codex environment | `halte use codex --global --native` |
| Sign out while keeping session history | `halte auth logout codex` |
| Inspect storage directories | `halte config` |

See the [CLI reference](docs/cli.md) for completion scripts, exit behavior and [permanent profile removal](docs/cli.md#remove-local-data).

## How it works

Halte sets `CODEX_HOME` or `CLAUDE_CONFIG_DIR` for the launched process. On Unix, managed profiles always share [local history and selected settings](docs/cli.md#shared-history) with the native provider home. Quota checks are optional. Shells without the integration, absolute executable paths and IDE launches can bypass the selection. Use the absolute path of the original executable to bypass both zsh functions and PATH launchers.

**Treat profile directories as sensitive.** Codex stores credentials in files. Claude Code can use macOS Keychain. Keep profile directories, session logs and raw authentication output out of issues and commits. See [storage design](docs/storage.md) and [platform paths](docs/development.md#platform-directories).

## Roadmap

- [x] Account management and zsh integration
- [ ] Local usage reports by account and model
- [ ] Subscription and quota monitoring
- [ ] Desktop and macOS menu bar interface
- [ ] Local API proxy

## Development

Follow a command from the CLI into the Rust library in the [development guide](docs/development.md). Run these checks from the workspace root.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo doc --workspace --no-deps --locked
```
