# Halte CLI

[Project overview](../README.md) · [Platform directories](development.md#platform-directories)

## Command reference

| Command | Purpose |
|---|---|
| `halte` | Open the interactive screen |
| `halte auth login <provider>` | Sign in with Codex or Claude Code |
| `halte auth list [provider] [--signed-out] [--ids] [--json]` | List stored profiles |
| `halte current [provider]` | Show the account in use for every provider, or print one provider's email or `native` |
| `halte auth status [provider] [--local] [--json]` | Compare managed selections with provider CLI identities |
| `halte use <provider> <email-or-id>` | Pin a profile in the current integrated zsh terminal |
| `halte use <provider> --global <email-or-id>` | Save the default for all unpinned terminals |
| `halte use <provider> --native` | Use the original environment here |
| `halte use <provider> --reset` | Follow the global default again |
| `halte use <provider> --global --native` | Use the original CLI environment |
| `halte auth logout <provider> [email-or-id]` | Sign out a managed account, the selected one by default |
| `halte auth remove <provider> <email-or-id> [--signed-out] [--yes]` | Delete one local profile and its history |
| `halte doctor [provider]` | Check PATH, shell integration and storage |
| `halte completion <shell>` | Generate a shell completion script |
| `halte config [--json]` | Print resolved storage directories |
| `halte shell zsh` | Print the shell integration |
| `halte run <provider> [args...]` | Launch a managed profile directly and forward arguments |
| `halte shims <directory>` | Create Unix launchers for both providers |
| `halte quota [provider] [--json]` | Show the usage windows of each selected account |
| `halte auto [provider] [on/off]` | Show or set limit checks before launching a conversation |
| `halte --version` | Print the application version |

Commands are complete on their own and never prompt, so scripts can rely on them. Read-only commands without a provider show every provider. In a terminal, Halte prints trees and colors. When stdout is piped it prints tab-separated values. Set `NO_COLOR=1` to turn colors off.

### Interactive screen

Run `halte` to open a full-screen view of every provider with its accounts, quota and the account in use. Leave out a required argument, as in `halte use`, `halte auth login`, `halte auth logout`, `halte auth remove codex` or `halte run`, and the screen opens on that action instead. Outside a terminal these commands fail with the complete syntax.

| Key | Action |
|---|---|
| ↑/↓ or k/j | Move between rows |
| ←/→ or Tab | Switch provider |
| Enter or Space | Use the account in this terminal, or run the screen's action |
| g | Make it the global default |
| r | Run the provider with this account |
| a | Add an account (sign in) |
| o | Sign out |
| D or Delete | Remove the profile (asks y/N) |
| ? | Show all keys |
| Esc | Close the key list, cancel, or quit |
| q | Quit |

After an action Halte prints the equivalent command, for example `same as: halte use codex me@example.com`. Choosing an account for this terminal needs the zsh integration. Without it Halte prints the `export` line to evaluate yourself.

For scripts, specify the provider and selection explicitly. Menus and errors go to stderr. A successful command exits with 0, a runtime error with 1 and invalid arguments with 2. For machine-readable results, try `halte auth list --json` or `halte config --json`.

## Launch without zsh

Use `halte run codex resume --last` or `halte run claude --continue` with a managed account. To use the usual commands in any Unix shell, install launchers once and prepend the directory to PATH. For example, in a POSIX shell run

```sh
halte shims "$HOME/.local/share/halte/bin"
export PATH="$HOME/.local/share/halte/bin:$PATH"
halte doctor
```

Keep the original programs later on PATH. The launchers are symlinks to the current Halte binary. Remove those two symlinks to uninstall. Absolute paths and IDEs that use a different PATH can bypass Halte.

## Per-terminal accounts

Reload the integration after upgrading with `eval "$(halte shell zsh)"`. In two separate zsh terminals, run the following commands in the same project.

```sh
# Terminal A
halte use codex work@example.com
codex

# Terminal B
halte use codex personal@example.com
codex resume --last
```

Use `halte use claude` to choose from the menu. Launch with `claude` or `claude --continue`. With PATH launchers alone, use `eval "$(halte use claude work@example.com)"` and `eval "$(halte use claude --reset)"` in bash or zsh. For terminal changes the standalone binary prints shell code. With `--global` it saves the default directly.

For example, run `halte use codex work@example.com` here, then `halte use codex --global personal@example.com`. This shell still uses the work account. New independent terminals use the personal account. Run `halte use codex --reset` to follow the default here too.

A pin follows the shell and its child processes. Each provider has its own pin. It overrides global switches and disables automatic quota switching for that provider. Use `halte current codex` to see the effective selection. Status, quota and logout without a selector also use it. The default marker in `halte auth list` and the menu always shows the global selection. If a pinned profile is removed or signed out, choose another profile or run `halte use codex --reset`. A stale pin blocks launch to avoid using an unexpected account.

## Shared history

On Unix, every managed profile always uses the native provider home (`~/.codex` or `~/.claude`) for local history and selected settings. There is no setting to turn this off. A conversation started under one account appears in the resume list of every other account. In the same project, with two signed-in profiles, try

```sh
halte use codex --global personal@example.com
halte run codex
halte use codex --global work@example.com
halte run codex resume --last
```

For Claude use `halte run claude --continue`. Switching affects future launches. A provider can still restrict access to an existing conversation or its remote resources.

Close clients before upgrading. A profile joins the native home on its first managed launch. Entries the profile already had move beside its data under isolated-* names and are not merged. Deleting a profile deletes those backups. See [storage details](storage.md#workspace-sharing).

## Usage and automatic selection

```sh
halte quota codex --json
halte auto codex on
halte run codex resume --last
halte auto codex off
```

Codex queries the app server for current rate limits. Claude Code supplies usage through its [status line](https://code.claude.com/docs/en/statusline). In a managed session, feed the status line JSON to `halte quota claude --record`. For example, if you have no custom status line, merge this field into Claude settings with Halte on PATH.

```json
{"statusLine":{"type":"command","command":"halte quota claude --record && halte quota claude"}}
```

If you already have a status line script, pass a copy of its stdin to the recorder and keep your existing display. Each Claude account needs its own recent reading. Only usage windows and observation time are stored. Reports older than 15 minutes or past reset are ignored. Use `halte quota claude` to inspect the selection and `halte auto claude on` to opt in.

Auto mode checks a bare launch, Codex resume/exec/fork, and Claude continue/resume/print when the operation is the first argument. At 100% usage it checks other active profiles in email order and persists the first matching identity with available quota in every reported window. Missing evidence leaves the current selection in place. This can change which account processes the conversation. No running process is interrupted or retried. Reset times are Unix seconds.

## Use the installed CLIs from zsh

Build from the workspace root with Rust 1.89 or newer. To try the integration in the current terminal without editing startup files, run the following.

```zsh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
eval "$(halte shell zsh)"
halte auth list
halte current codex
```

For persistent use, install the binary with `cargo install --locked --path crates/halte-cli`. Ensure Cargo's bin directory is on PATH, then put `eval "$(halte shell zsh)"` at the end of ~/.zshrc. Open a new terminal or run the line in each existing shell. Remove that line and restart zsh to uninstall the integration.

### Check the environment and enable completion

Run `halte doctor codex` to check just Codex or `halte doctor` for both providers. The command checks executable files on PATH, local metadata, profile directories and storage permissions without creating directories. It exits with code 1 on a failed check. A missing zsh integration marker is a warning. The marker is inherited from the shell that evaluated the integration script. Check `whence -v codex claude` to inspect the current shell directly.

For completion in the current zsh session, initialize completion once if needed, then source the generated script.

```zsh
autoload -Uz compinit && compinit
source <(halte completion zsh)
```

Completion scripts are also available for Bash, Fish, Elvish and PowerShell. The account switching functions currently support zsh.

### Check the selected identity

By default, `halte auth status` queries the provider CLI for each selected managed profile. Codex uses `account/read` with token refresh disabled. Claude uses `auth status --json`. Each query has a 20-second timeout. The result reflects what the CLI reports. It cannot guarantee remote token validity or remaining quota.

TSV columns are provider, stored email (or `-`) and status. JSON adds a `status` field to each profile record. A failed check returns exit code 1 after reporting all providers. Use `auth status --local` for the previous selection-only format and no provider process.

| Status | Meaning |
|---|---|
| `signed_in` | The provider reports the expected email |
| `native` | No managed profile is selected, so the native environment was skipped |
| `signed_out` | The provider reports no account |
| `mismatch` | The provider reports a different email |
| `unavailable` | Halte could not read the profile or query its provider |

### Switch accounts

```zsh
halte auth login codex
halte auth login claude
halte auth list --ids
halte use codex --global me@example.com
codex
claude
```

Choose an email from `halte auth list` or run `halte use codex --global` to select a profile with ↑/↓ and Enter. Esc cancels. Omit the provider from `halte use` or `halte use --global` to choose it first. Scripts must supply an email, ID or `--native`.

The browser flow returns the email after authentication. Halte checks it against active profiles for the same provider, ignoring ASCII case. A duplicate leaves the existing selection and profile intact and discards the new local directory. This check does not revoke browser authorization or erase external Keychain entries. The first login for each provider becomes its default unless you explicitly selected native mode. For duplicate emails saved by older versions, use the ID from column four. Use `halte help use` for details.

The zsh functions start the installed programs with the terminal pin or the latest global selection. They forward the argument list and leave the current directory and terminal attached. On Unix, Rust replaces the launcher process with the provider via `exec`. A switch affects the next launch. Already running clients keep their original environment.

### Return to your original login

```zsh
halte use codex --global --native
halte use claude --global --native
```

Native mode uses the original environment. For a single invocation, use `command codex` or `command claude`. Existing aliases and functions take precedence. Check with `whence -v codex claude`. Absolute executable paths, IDE integrations and shells without the functions bypass Halte. The command `halte run codex` requires a managed profile.

**Storage boundary.** Halte switches the provider's supported configuration directory through `CODEX_HOME` or `CLAUDE_CONFIG_DIR`. Each login keeps separate authentication. Shared files point to the original provider home, so edits can also affect native sessions. Native mode inherits the shell environment. Halte does not merge histories, copy tokens between clients or change the CLI binaries. Use Halte login and logout for managed profiles so that provider-side account changes do not leave stale metadata. `current` reports the local selection, not a live verification.

### CLI help

Run `halte --help` or `halte help auth login`. From a source checkout, `cargo run -q -- --help` also works.

Codex stores credentials in a private profile directory using its file backend. Treat the entire directory as sensitive. Claude Code can use a separate macOS Keychain entry for each profile. Halte saves the email in account.json and lets the official clients manage credentials. Login requires a provider response with a usable email. A failed identity lookup does not select a new profile or revoke provider-side authorization.

## Sign out

Choose one command. Omitting the selector signs out the default profile for that provider.

```sh
cargo run -q -- auth logout codex
cargo run -q -- auth logout claude me@example.com
```

For duplicate emails saved by older versions, run `cargo run -q -- auth list codex --ids` and pass the fourth column to `auth logout codex` in place of the email.

Halte runs `codex logout` or `claude auth logout` with the selected profile directory. A successful logout hides the profile from the default listing, switching, and launching. Halte preserves the local directory and session files. Signing in again creates a fresh profile.

If you sign out the default, the first remaining profile for that provider becomes the default, ordered by email and then ID. With no profiles left, direct CLI commands return to the original native environment. Signing out another profile leaves the current selection unchanged.

### Remove local data

`auth remove` permanently deletes the chosen profile directory, including local settings, credentials stored there and session history. Close clients using it first. Removal does not revoke the remote login or clear external Keychain entries. To sign out first, run `auth logout`, then find the retained profile by ID.

```sh
halte auth list codex --signed-out --ids
halte auth remove codex PROFILE_ID --signed-out
```

Without `--signed-out`, removal searches active profiles only. The command asks for confirmation and defaults to cancellation. A script must explicitly pass `--yes`. Removing the selected profile uses the same fallback order as logout.
