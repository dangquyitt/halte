<h1 align="center">ModelDock</h1>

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

## About the project

ModelDock keeps your work and personal logins separate. Sign in once per account, choose a profile, then run the same `codex` or `claude` command you use today. Each provider has its own selection.

```console
$ modeldock auth current codex
personal@example.com
$ modeldock auth switch codex work@example.com
$ modeldock auth current codex
work@example.com
$ modeldock auth current claude
personal@example.com
```

**Switches apply to the next launch** in every integrated zsh terminal. Running sessions keep their original account. ModelDock is under active development with macOS and zsh as the primary environment.

## Getting started

### Prerequisites

- [Rust and Cargo](https://rustup.rs/) 1.89 or newer
- [Codex CLI](https://github.com/openai/codex) or [Claude Code](https://code.claude.com/docs/en/overview) on your PATH
- zsh integration or [PATH launchers](docs/cli.md#launch-without-zsh) for switching through the original CLI commands

### Installation

From the root of a local checkout, install the CLI and enable the shell functions in the current terminal.

```zsh
cargo install --locked --path crates/modeldock
export PATH="$HOME/.cargo/bin:$PATH"
eval "$(modeldock shell zsh)"
modeldock doctor codex
```

For Claude Code, run `modeldock doctor claude` instead. To enable switching in new terminals, add the `eval` line to `~/.zshrc` after configuring PATH. To try the CLI without installing it, see the [local build instructions](docs/cli.md#use-the-installed-clis-from-zsh).

## Usage

### Add two accounts and choose one

```zsh
modeldock auth login codex
modeldock auth login codex
modeldock auth list codex
modeldock auth switch codex
codex
```

Choose a different account in the browser on the second login. ModelDock rejects a second active profile with the same provider and email. The switch command opens a numbered menu. For scripts, pass an email or profile ID directly.

### Inspect or restore a selection

| Goal | Command |
| --- | --- |
| Check the identity reported by each managed CLI | `modeldock auth status` |
| Read local selections without starting providers | `modeldock auth status --local --json` |
| Choose a Claude Code account | `modeldock auth switch claude work@example.com` |
| Restore the original Codex environment | `modeldock auth switch codex --native` |
| Sign out while keeping session history | `modeldock auth logout codex` |
| Inspect storage directories | `modeldock config paths` |

See the [CLI reference](docs/cli.md) for completion scripts, exit behavior and [permanent profile removal](docs/cli.md#remove-local-data).

## How it works

ModelDock sets `CODEX_HOME` or `CLAUDE_CONFIG_DIR` for the launched process. By default each profile has its own settings and session history. On Unix, opt into [shared history and quota checks](docs/cli.md#shared-history) per provider. Shells without the integration, absolute executable paths and IDE launches can bypass the selection. Use the absolute path of the original executable to bypass both zsh functions and PATH launchers.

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
