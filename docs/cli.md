# ModelDock CLI

[Project overview](../README.md) · [Platform directories](development.md#platform-directories)

## Command reference

| Command | Purpose |
|---|---|
| `mdk auth login [provider]` | Sign in with Codex or Claude Code |
| `mdk auth list [provider] [--signed-out] [--ids] [--json]` | List stored profiles |
| `mdk current <provider>` | Print one email or `native` |
| `mdk auth status [provider] [--local] [--json]` | Compare managed selections with provider CLI identities |
| `mdk use --global [provider] [email-or-id]` | Save the default for all unpinned terminals |
| `mdk use [provider] [email-or-id]` | Pin a profile in the current integrated zsh terminal |
| `mdk use <provider> --native` | Use the original environment here |
| `mdk use <provider> --reset` | Follow the global default again |
| `mdk use <provider> --global --native` | Use the original CLI environment |
| `mdk auth logout <provider> [email-or-id]` | Sign out a managed account |
| `mdk auth remove <provider> <email-or-id> [--signed-out] [--yes]` | Delete one local profile and its history |
| `mdk doctor [provider]` | Check PATH, shell integration and storage |
| `mdk completion <shell>` | Generate a shell completion script |
| `mdk config [--json]` | Print resolved storage directories |
| `mdk shell zsh` | Print the shell integration |
| `mdk run <provider> [args...]` | Launch a managed profile directly and forward arguments |
| `mdk shims <directory>` | Create Unix launchers for both providers |
| `mdk share <provider> on/off` | Use the default local history and selected settings |
| `mdk quota <provider> [--json]` | Show the selected account's usage windows |
| `mdk auto <provider> on/off` | Check limits before launching a conversation |
| `mdk --version` | Print the application version |

Run `mdk` for a quick overview and `mdk auth --help` for account management. In a terminal, `mdk auth login`, `mdk use` and `mdk use --global` can prompt for a provider. Use ↑/↓ and Enter to select or Esc to cancel.

For scripts, specify the provider and selection explicitly. Menus and errors go to stderr. A successful command exits with 0, a runtime error with 1 and invalid arguments with 2. For machine-readable results, try `mdk auth list --json` or `mdk config --json`.

## Launch without zsh

Use `mdk run codex resume --last` or `mdk run claude --continue` with a managed account. To use the usual commands in any Unix shell, install launchers once and prepend the directory to PATH. For example, in a POSIX shell run

```sh
mdk shims "$HOME/.local/share/modeldock/bin"
export PATH="$HOME/.local/share/modeldock/bin:$PATH"
mdk doctor
```

Keep the original programs later on PATH. The launchers are symlinks to the current ModelDock binary. Remove those two symlinks to uninstall. Absolute paths and IDEs that use a different PATH can bypass ModelDock.

## Per-terminal accounts

Reload the integration after upgrading with `eval "$(mdk shell zsh)"`. In two separate zsh terminals, run the following commands in the same project.

```sh
# Terminal A
mdk use codex work@example.com
codex

# Terminal B
mdk use codex personal@example.com
codex resume --last
```

Use `mdk use claude` to choose from the menu. Launch with `claude` or `claude --continue`. With PATH launchers alone, use `eval "$(mdk use claude work@example.com)"` and `eval "$(mdk use claude --reset)"` in bash or zsh. For terminal changes the standalone binary prints shell code. With `--global` it saves the default directly.

For example, run `mdk use codex work@example.com` here, then `mdk use codex --global personal@example.com`. This shell still uses the work account. New independent terminals use the personal account. Run `mdk use codex --reset` to follow the default here too.

A pin follows the shell and its child processes. Each provider has its own pin. It overrides global switches and disables automatic quota switching for that provider. Use `mdk current codex` to see the effective selection. Status, quota and logout without a selector also use it. The default marker in `mdk auth list` and the menu always shows the global selection. If a pinned profile is removed or signed out, choose another profile or run `mdk use codex --reset`. A stale pin blocks launch to avoid using an unexpected account.

## Shared history

Close running clients before toggling sharing. Enable it **before** starting the conversation you want to continue. In the same project, with two signed-in profiles, try

```sh
mdk share codex on
mdk use codex --global personal@example.com
mdk run codex
mdk use codex --global work@example.com
mdk run codex resume --last
```

For Claude use `mdk share claude on` and `mdk run claude --continue`. Switching affects future launches. A provider can still restrict access to an existing conversation or its remote resources.

**Sharing is on by default on Unix**, including after upgrading if there is no saved sharing preference. Close clients before upgrading. To keep profiles isolated, switch sharing off before the first managed launch. All managed profiles for that provider can see the shared local files, including transcripts from the default home. Existing private histories stay separate. Use `mdk share codex off` or `mdk share claude off` to restore them. Deleting a profile deletes its private backups. See [storage details](storage.md#workspace-sharing).

## Usage and automatic selection

```sh
mdk quota codex --json
mdk auto codex on
mdk run codex resume --last
mdk auto codex off
```

Codex queries the app server for current rate limits. Claude Code supplies usage through its [status line](https://code.claude.com/docs/en/statusline). In a managed session, feed the status line JSON to `mdk quota claude --record`. For example, if you have no custom status line, merge this field into Claude settings with ModelDock on PATH.

```json
{"statusLine":{"type":"command","command":"mdk quota claude --record && mdk quota claude"}}
```

If you already have a status line script, pass a copy of its stdin to the recorder and keep your existing display. Each Claude account needs its own recent reading. Only usage windows and observation time are stored. Reports older than 15 minutes or past reset are ignored. Use `mdk quota claude` to inspect the selection and `mdk auto claude on` to opt in.

Auto mode checks a bare launch, Codex resume/exec/fork, and Claude continue/resume/print when the operation is the first argument. At 100% usage it checks other active profiles in email order and persists the first matching identity with available quota in every reported window. Missing evidence leaves the current selection in place. This can change which account processes the conversation. No running process is interrupted or retried. Reset times are Unix seconds.

## Use the installed CLIs from zsh

Build from the workspace root with Rust 1.89 or newer. To try the integration in the current terminal without editing startup files, run the following.

```zsh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
eval "$(mdk shell zsh)"
mdk auth list
mdk current codex
```

For persistent use, install the binary with `cargo install --locked --path crates/modeldock`. Ensure Cargo's bin directory is on PATH, then put `eval "$(mdk shell zsh)"` at the end of ~/.zshrc. Open a new terminal or run the line in each existing shell. Remove that line and restart zsh to uninstall the integration.

### Check the environment and enable completion

Run `mdk doctor codex` to check just Codex or `mdk doctor` for both providers. The command checks executable files on PATH, local metadata, profile directories and storage permissions without creating directories. It exits with code 1 on a failed check. A missing zsh integration marker is a warning. The marker is inherited from the shell that evaluated the integration script. Check `whence -v codex claude` to inspect the current shell directly.

For completion in the current zsh session, initialize completion once if needed, then source the generated script.

```zsh
autoload -Uz compinit && compinit
source <(mdk completion zsh)
```

Completion scripts are also available for Bash, Fish, Elvish and PowerShell. The account switching functions currently support zsh.

### Check the selected identity

By default, `mdk auth status` queries the provider CLI for each selected managed profile. Codex uses `account/read` with token refresh disabled. Claude uses `auth status --json`. Each query has a 20-second timeout. The result reflects what the CLI reports. It cannot guarantee remote token validity or remaining quota.

TSV columns are provider, stored email (or `-`) and status. JSON adds a `status` field to each profile record. A failed check returns exit code 1 after reporting all providers. Use `auth status --local` for the previous selection-only format and no provider process.

| Status | Meaning |
|---|---|
| `signed_in` | The provider reports the expected email |
| `native` | No managed profile is selected, so the native environment was skipped |
| `signed_out` | The provider reports no account |
| `mismatch` | The provider reports a different email |
| `unavailable` | ModelDock could not read the profile or query its provider |

### Switch accounts

```zsh
mdk auth login codex
mdk auth login claude
mdk auth list --ids
mdk use codex --global me@example.com
codex
claude
```

Choose an email from `mdk auth list` or run `mdk use codex --global` to select a profile with ↑/↓ and Enter. Esc cancels. Omit the provider from `mdk use` or `mdk use --global` to choose it first. Scripts must supply an email, ID or `--native`.

The browser flow returns the email after authentication. ModelDock checks it against active profiles for the same provider, ignoring ASCII case. A duplicate leaves the existing selection and profile intact and discards the new local directory. This check does not revoke browser authorization or erase external Keychain entries. The first login for each provider becomes its default unless you explicitly selected native mode. For duplicate emails saved by older versions, use the ID from column four. Use `mdk help use` for details.

The zsh functions start the installed programs with the terminal pin or the latest global selection. They forward the argument list and leave the current directory and terminal attached. On Unix, Rust replaces the launcher process with the provider via `exec`. A switch affects the next launch. Already running clients keep their original environment.

### Return to your original login

```zsh
mdk use codex --global --native
mdk use claude --global --native
```

Native mode uses the original environment. For a single invocation, use `command codex` or `command claude`. Existing aliases and functions take precedence. Check with `whence -v codex claude`. Absolute executable paths, IDE integrations and shells without the functions bypass ModelDock. The command `mdk run codex` requires a managed profile.

**Storage boundary.** ModelDock switches the provider's supported configuration directory through `CODEX_HOME` or `CLAUDE_CONFIG_DIR`. Each login keeps separate authentication. Shared files point to the original provider home, so edits can also affect native sessions. Native mode inherits the shell environment. ModelDock does not merge histories, copy tokens between clients or change the CLI binaries. Use ModelDock login and logout for managed profiles so that provider-side account changes do not leave stale metadata. `current` reports the local selection, not a live verification.

### CLI help

Run `mdk --help` or `mdk help auth login`. From a source checkout, `cargo run -q -- --help` also works.

Codex stores credentials in a private profile directory using its file backend. Treat the entire directory as sensitive. Claude Code can use a separate macOS Keychain entry for each profile. ModelDock saves the email in account.json and lets the official clients manage credentials. Login requires a provider response with a usable email. A failed identity lookup does not select a new profile or revoke provider-side authorization.

## Sign out

Choose one command. Omitting the selector signs out the default profile for that provider.

```sh
cargo run -q -- auth logout codex
cargo run -q -- auth logout claude me@example.com
```

For duplicate emails saved by older versions, run `cargo run -q -- auth list codex --ids` and pass the fourth column to `auth logout codex` in place of the email.

ModelDock runs `codex logout` or `claude auth logout` with the selected profile directory. A successful logout hides the profile from the default listing, switching, and launching. ModelDock preserves the local directory and session files. Signing in again creates a fresh profile.

If you sign out the default, the first remaining profile for that provider becomes the default, ordered by email and then ID. With no profiles left, direct CLI commands return to the original native environment. Signing out another profile leaves the current selection unchanged.

### Remove local data

`auth remove` permanently deletes the chosen profile directory, including local settings, credentials stored there and session history. Close clients using it first. Removal does not revoke the remote login or clear external Keychain entries. To sign out first, run `auth logout`, then find the retained profile by ID.

```sh
mdk auth list codex --signed-out --ids
mdk auth remove codex PROFILE_ID --signed-out
```

Without `--signed-out`, removal searches active profiles only. The command asks for confirmation and defaults to cancellation. A script must explicitly pass `--yes`. Removing the selected profile uses the same fallback order as logout.
