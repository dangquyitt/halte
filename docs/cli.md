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
| `halte use <provider> <email-or-id>` | Save a default across terminals |
| `halte use <provider> --native` | Use the provider's original environment by default |
| `halte --account <email-or-id> <provider> [args...]` | Launch once with a managed account |
| `halte auth logout <provider> [email-or-id]` | Sign out a managed account, the selected one by default |
| `halte auth remove <provider> <email-or-id> [--signed-out] [--yes]` | Delete one profile and its private data |
| `halte doctor [provider]` | Check PATH and storage |
| `halte completion <shell>` | Generate a shell completion script |
| `halte config [--json]` | Print resolved storage directories |
| `halte codex [args...]` | Launch Codex with the current selection |
| `halte claude [args...]` | Launch Claude Code with the current selection |
| `halte quota [provider] [--json]` | Show the usage windows of each selected account |
| `halte quota claude --record [--json]` | Save and print usage from the running Claude session |
| `halte auto [provider] [on/off]` | Show or set limit checks before launching a conversation |
| `halte --version` | Print the application version |

For scripts, supply all required arguments and use `--yes` to confirm profile removal. Read-only commands without a provider show every provider. In a terminal, Halte prints trees and colors. When stdout is piped it prints tab-separated values. Set `NO_COLOR=1` to turn colors off.

### Interactive screen

Run `halte` to open a full-screen view of every provider with its accounts, quota and the account in use. Leave out a required argument, as in `halte use`, `halte auth login`, `halte auth logout` or `halte auth remove codex`, and the screen opens on that action instead. Outside a terminal these commands fail with the complete syntax.

| Key | Action |
|---|---|
| ↑/↓ or k/j | Move within the current provider, wrapping at either end |
| Tab / Shift+Tab | Switch to the next / previous provider and restore its highlighted row |
| Enter | Launch the highlighted account once on the home screen, or perform the current screen’s action |
| Space | Save the highlighted account as Halte’s default and stay in the menu |
| a | Add an account (sign in) |
| o | Sign out |
| D or Delete | Remove the profile (asks y/N) |
| ? | Show all keys |
| Esc | Close the key list, cancel, or quit |
| q | Quit |
| Ctrl+C | Interrupt Halte and return exit code 130 |

On the home screen, `▸` marks the cursor and `●` marks Halte’s saved default. Press **Space** on the system login to use the native environment for future Halte launches. Changing the default leaves the original CLI login and running sessions alone. In `halte use`, **Enter** saves the default and closes the picker.

The first visit to a provider highlights its default account when available. Halte remembers each provider’s highlighted row until you close the screen.

After an action Halte prints the equivalent command, for example `same as: halte use codex me@example.com`.

For scripts, specify the provider and selection explicitly. Menus and errors go to stderr. A successful command exits with 0, a Halte runtime error with 1 and invalid Halte arguments with 2. [Direct launches](#direct-launches) preserve the provider’s exit status. For machine-readable results, try `halte auth list --json` or `halte config --json`.

## Direct launches

Run either CLI directly through Halte without editing your shell configuration.

```sh
halte codex resume --last
halte claude --resume
halte claude --remote-control
halte --account work@example.com codex resume --last
```

Place `--account <email-or-id>` or `--account=<email-or-id>` before the provider to use a managed profile for one launch. This disables automatic switching for that launch and leaves the saved default unchanged. Bare `codex` and `claude` commands run independently of Halte.

Everything after the provider name goes to that CLI in order, including `--help`, `--version` and a literal `--`. Use `halte help codex` for the launcher and `halte codex --help` for Codex itself. In managed mode, Halte may prepend a Codex credential-store override to keep authentication in the profile.

On Unix, Halte replaces itself with the provider using `exec`. The provider keeps the working directory, terminal, standard streams and PID. Its exit status or terminating signal goes directly to the caller. A missing provider returns 127. A provider that cannot be executed returns 126.

## Shared history

On Unix, every managed profile always uses the native provider home (`~/.codex` or `~/.claude`) for local history and selected settings. There is no setting to turn this off. A conversation started under one account appears in the resume list of every other account. In the same project, with two signed-in profiles, try

```sh
halte use codex personal@example.com
halte codex
halte use codex work@example.com
halte codex resume --last
```

For Claude use `halte claude --continue`. Switching affects future launches. A provider can still restrict access to an existing conversation or its remote resources.

Close clients before upgrading. A profile joins the native home on its first managed launch. Entries the profile already had move beside its data under isolated-* names and are not merged. Deleting a profile deletes those backups. See [storage details](storage.md#workspace-sharing).

## Usage and automatic selection

```sh
halte quota codex --json
halte auto codex on
halte codex resume --last
halte auto codex off
```

Codex queries the app server for current rate limits. Claude Code supplies usage through its [status line](https://code.claude.com/docs/en/statusline). In a managed session, feed the status line JSON to `halte quota claude --record`. The recorder prints usage for the running profile even when another account is the default. If you have no custom status line, merge this field into Claude settings with Halte on PATH.

```json
{"statusLine":{"type":"command","command":"halte quota claude --record"}}
```

If you already have a status line script, pass a copy of its stdin to the recorder and keep your existing display. Each Claude account needs its own recent reading. Only usage windows and observation time are stored. Reports older than 15 minutes or past reset are ignored. Use `halte quota claude` to inspect the selection and `halte auto claude on` to opt in.

Auto mode checks a bare launch, Codex resume/exec/fork, and Claude continue/resume/print when the operation is the first argument. At 100% usage it checks other active profiles in email order and persists the first matching identity with available quota in every reported window. Missing evidence leaves the current selection in place. This can change which account processes the conversation. No running process is interrupted or retried. Reset times are Unix seconds.

## Local build

Build from the workspace root with Rust 1.89 or newer.

```sh
cargo build --locked
./target/debug/halte codex --help
./target/debug/halte claude --version
```

### Check the environment and enable completion

Run `halte doctor codex` to check just Codex or `halte doctor` for both providers. The command checks executable files on PATH, local metadata, profile directories and storage permissions without creating directories. It exits with code 1 on a failed check.

For completion in the current zsh session, initialize completion once if needed, then source the generated script.

```zsh
autoload -Uz compinit && compinit
source <(halte completion zsh)
```

Completion scripts are also available for Bash, Fish, Elvish and PowerShell.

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
halte use codex me@example.com
halte codex
halte claude
```

Choose an email from `halte auth list` or run `halte use codex` to select a profile with ↑/↓ and Enter. Esc cancels. Omit the provider from `halte use` to choose it first. Scripts must supply an email, ID or `--native`.

The browser flow returns the email after authentication. Halte checks it against active profiles for the same provider, ignoring ASCII case. A duplicate leaves the existing selection and profile intact and discards the new local directory. This check does not revoke browser authorization or erase external Keychain entries. The first login for each provider becomes its default unless you explicitly selected native mode. For duplicate emails saved by older versions, use the ID from column four. Use `halte help use` for details.

### Return to your original login

```zsh
halte use codex --native
halte use claude --native
```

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
