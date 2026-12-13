<h1 align="center">Halte</h1>

<p align="center">
  Switch between Codex and Claude Code accounts from your terminal.
</p>

<p align="center">
  <img alt="Rust 2024 edition" src="https://img.shields.io/badge/Rust-2024-d26932">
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

Halte keeps your work and personal logins separate. Sign in once per account, choose a profile, then run `halte codex` or `halte claude` with your usual arguments. No shell integration is required. Each provider has its own selection.

**Switches apply to the next Halte launch.** Running sessions keep their original account. Bare `codex` and `claude` commands use your existing setup. Halte is under active development on macOS.

## Getting started

### Prerequisites

- [Rust and Cargo](https://rustup.rs/) 1.89 or newer
- [Codex CLI](https://github.com/openai/codex) or [Claude Code](https://code.claude.com/docs/en/overview) on your PATH

### Installation

From the root of a local checkout, install the CLI. Ensure Cargo’s bin directory is on your PATH.

```sh
cargo install --locked --path crates/halte-cli
halte doctor codex
```

For Claude Code, run `halte doctor claude`. You can also [build and run locally](docs/cli.md#local-build).

## Usage

### Add two accounts and choose one

```sh
halte auth login codex
halte auth login codex
halte auth list codex
halte use codex work@example.com
halte codex
halte codex resume --last
```

Choose a different account in the browser on the second login. Halte rejects a second active profile with the same provider and email. Use `halte use codex <email>` to save a default across terminals.

For one launch, use `halte --account personal@example.com codex`. Everything after `codex` or `claude` goes to the original CLI, including `--help`.

Run `halte` to [choose an account](docs/cli.md#interactive-screen). Use **↑/↓** to move within a provider and **Tab** or **Shift+Tab** to switch providers. Press **Enter** to launch once or **Space** to save the highlighted account as Halte’s default without leaving the menu. In `halte use codex`, **Enter** saves the default and closes the picker.

### Inspect or restore a selection

| Goal | Command |
| --- | --- |
| Check the identity reported by each managed CLI | `halte auth status` |
| Read local selections without starting providers | `halte auth status --local --json` |
| Choose a Claude Code account | `halte use claude work@example.com` |
| Launch once with a different account | `halte --account work@example.com codex` |
| Restore the original Codex environment | `halte use codex --native` |
| Sign out while keeping session history | `halte auth logout codex` |
| Inspect storage directories | `halte config` |

See the [CLI reference](docs/cli.md) for completion scripts, exit behavior and [permanent profile removal](docs/cli.md#remove-local-data).

## How it works

Halte sets `CODEX_HOME` or `CLAUDE_CONFIG_DIR` for the launched process. On Unix, managed profiles always share [local history and selected settings](docs/cli.md#shared-history) with the native provider home. Quota checks are optional.

**Treat profile directories as sensitive.** Codex stores credentials in files. Claude Code can use macOS Keychain. Keep profile directories, session logs and raw authentication output out of issues and commits. See [storage design](docs/storage.md) and [platform paths](docs/development.md#platform-directories).

## Roadmap

- [x] Account management and direct CLI launches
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
