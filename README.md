# Halte

Switch between work and personal accounts in the official Codex and Claude Code CLIs. Run `halte` to pick an account, or launch directly with your usual arguments.

```sh
halte codex resume --last
halte claude --remote-control
```

Press **Space** or run `halte use` to save the account for the next launch. With the shims on PATH, plain `codex` and `claude` follow the same selection. Running sessions keep their current accounts.

**Session history** is isolated per managed account by default. To resume across accounts on Unix, press **g** in the picker and choose the same group for each account. Auto-switch stays within that group. Configure [user settings, MCP servers and tools](docs/storage.md#user-configuration) in the original CLI home. Each profile picks up changes at its next launch.

## Install from source

Install [Rust and Cargo](https://rustup.rs/) 1.89 or newer. Put Cargo’s bin directory and either [Codex CLI](https://github.com/openai/codex) or [Claude Code](https://code.claude.com/docs/en/overview) on your PATH. Halte is developed primarily on macOS.

From the repository root, run

```sh
cargo install --locked --path crates/halte-cli
halte setup
```

Open a new terminal and run `halte doctor`. If you only use one provider, run `halte doctor codex` or `halte doctor claude`. Setup updates the shell startup file and offers to create a managed login for each installed provider. [Setup and troubleshooting](docs/cli.md#shims).

To remove Halte, close sessions using its profiles and run `halte uninstall`. Confirming permanently deletes Halte’s managed accounts and private data. The original Codex and Claude installations and their home directories stay in place.

## Pick an account

Halte only launches managed accounts. Sign in once through Halte, even if you already use the same email in the original CLI. Your original login remains in place. If you skipped sign-in during setup, open `halte` and press **a**. If you previously selected Native, choose an existing profile with **Space** or sign in to create one.

With shims active, `codex login`, `claude auth login` and the shorthand `claude login` add a new account and select it for future launches. To add a different account, press **a** or run the login command for your provider and follow the browser prompts. After signing in from the picker, press **Enter** to launch the new account.

```sh
halte auth login codex
halte auth login claude
```

Each successful login sets the new account as the default for that provider. Open `halte` to switch accounts.

| In the picker | Action |
| --- | --- |
| ↑ / ↓ | Move between accounts |
| Tab / Shift+Tab or ← / → | Switch providers |
| Enter | Launch once with the highlighted account |
| Space | Save it as the default and stay in the picker |
| t | Toggle auto-switch for the highlighted provider. Only accounts in the same group can switch |
| u | Open the usage table by day, week or month |
| g | Manage history groups. **Space** or **Enter** selects, **r** renames and **D** deletes an empty group |
| r / s | Refresh accounts and quota / toggle signed-out profiles |
| ? / q | Show shortcuts / quit |

## Switch from the command line

Use emails from `halte auth list`. Replace `codex` with `claude` to manage Claude Code.

```sh
halte use codex work@example.com
halte --account personal@example.com codex resume --last
halte current codex   # show the saved default
halte auth list codex # list signed-in accounts and their groups
halte group codex     # show accounts by group
```

Place Halte options **before** the provider name. Everything after it goes to the provider. Use `halte help codex` for launcher help and `halte codex --help` for Codex help.

## Guides

- [CLI and keyboard reference](docs/cli.md) covers account management, scripting and troubleshooting.
- [Quota and automatic switching](docs/cli.md#quota-and-automatic-switching) explains how to check limits and opt in to switching.
- [Tokens and cost](docs/cli.md#tokens-and-cost) covers `halte usage`, which shows tokens and their estimated API cost by day, week or month.
- [Storage and privacy](docs/storage.md) covers `~/.halte`, the `HALTE_HOME` override, shared files and profile removal.
- [Development](docs/development.md) maps the Rust workspace and its tests.
