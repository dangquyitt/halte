# ModelDock CLI

[Project overview](../README.md) · [Platform directories](development.md#platform-directories)

## Command reference

| Command | Purpose |
|---|---|
| `modeldock auth login <provider>` | Sign in with Codex or Claude Code |
| `modeldock auth list [provider] [--signed-out] [--ids] [--json]` | List stored profiles |
| `modeldock auth current <provider>` | Print one email or `native` |
| `modeldock auth status [provider] [--local] [--json]` | Compare managed selections with provider CLI identities |
| `modeldock auth switch <provider> [email-or-id]` | Select a managed account by name, ID or number in a terminal |
| `modeldock auth switch <provider> --native` | Use the original CLI environment |
| `modeldock auth logout <provider> [email-or-id]` | Sign out a managed account |
| `modeldock auth remove <provider> <email-or-id> [--signed-out] [--yes]` | Delete one local profile and its history |
| `modeldock doctor [provider]` | Check PATH, shell integration and storage |
| `modeldock completion <shell>` | Generate a shell completion script |
| `modeldock config paths [--json]` | Print resolved storage directories |
| `modeldock shell zsh` | Print the shell integration |
| `modeldock run <provider> [args...]` | Launch a managed profile directly and forward arguments |
| `modeldock shims <directory>` | Create Unix launchers for both providers |
| `modeldock share <provider> on/off` | Use the default local history and selected settings |
| `modeldock quota <provider> [--json]` | Show the selected account's usage windows |
| `modeldock auto <provider> on/off` | Check limits before launching a conversation |
| `modeldock version` | Print the application version |

Use `modeldock auth --help` to browse account commands. For compatibility, the original top-level `login`, `logout`, `list`, `current`, and `switch` commands still work. Bare `modeldock config` still prints paths.

## Launch without zsh

Use `modeldock run codex resume --last` or `modeldock run claude --continue` with a managed account. To use the usual commands in any Unix shell, install launchers once and prepend the directory to PATH. For example, in a POSIX shell run

```sh
modeldock shims "$HOME/.local/share/modeldock/bin"
export PATH="$HOME/.local/share/modeldock/bin:$PATH"
modeldock doctor
```

Keep the original programs later on PATH. The launchers are symlinks to the current ModelDock binary. Remove those two symlinks to uninstall. Absolute paths and IDEs that use a different PATH can bypass ModelDock.

## Shared history

Close running clients before toggling sharing. Enable it **before** starting the conversation you want to continue. In the same project, with two signed-in profiles, try

```sh
modeldock share codex on
modeldock switch codex personal@example.com
modeldock run codex
modeldock switch codex work@example.com
modeldock run codex resume --last
```

For Claude use `modeldock share claude on` and `modeldock run claude --continue`. Switching affects future launches. A provider can still restrict access to an existing conversation or its remote resources.

Sharing is off by default. All managed profiles for that provider can see the shared local files, including transcripts from the default home. Existing private histories stay separate. Use `modeldock share codex off` or `modeldock share claude off` to restore them. Deleting a profile deletes its private backups. See [storage details](storage.md#workspace-sharing).

## Usage and automatic selection

```sh
modeldock quota codex --json
modeldock auto codex on
modeldock run codex resume --last
modeldock auto codex off
```

Codex queries the app server for current rate limits. Claude Code supplies usage through its [status line](https://code.claude.com/docs/en/statusline). In a managed session, feed the status line JSON to `modeldock quota claude --record`. For example, if you have no custom status line, merge this field into Claude settings with ModelDock on PATH.

```json
{"statusLine":{"type":"command","command":"modeldock quota claude --record && modeldock quota claude"}}
```

If you already have a status line script, pass a copy of its stdin to the recorder and keep your existing display. Each Claude account needs its own recent reading. Only usage windows and observation time are stored. Reports older than 15 minutes or past reset are ignored. Use `modeldock quota claude` to inspect the selection and `modeldock auto claude on` to opt in.

Auto mode checks a bare launch, Codex resume/exec/fork, and Claude continue/resume/print when the operation is the first argument. At 100% usage it checks other active profiles in email order and persists the first matching identity with available quota in every reported window. Missing evidence leaves the current selection in place. This can change which account processes the conversation. No running process is interrupted or retried. Reset times are Unix seconds.

## Use the installed CLIs from zsh

Build from the workspace root with Rust 1.89 or newer. To try the integration in the current terminal without editing startup files, run the following.

```zsh
cargo build --release --locked
export PATH="$PWD/target/release:$PATH"
eval "$(modeldock shell zsh)"
modeldock auth list
modeldock auth current codex
```

For persistent use, install the binary with `cargo install --locked --path crates/modeldock`. Ensure Cargo's bin directory is on PATH, then put `eval "$(modeldock shell zsh)"` at the end of ~/.zshrc. Open a new terminal or run the line in each existing shell. Remove that line and restart zsh to uninstall the integration.

### Check the environment and enable completion

Run `modeldock doctor codex` to check just Codex or `modeldock doctor` for both providers. The command checks executable files on PATH, local metadata, profile directories and storage permissions without creating directories. It exits with code 1 on a failed check. A missing zsh integration marker is a warning. The marker is inherited from the shell that evaluated the integration script. Check `whence -v codex claude` to inspect the current shell directly.

For completion in the current zsh session, initialize completion once if needed, then source the generated script.

```zsh
autoload -Uz compinit && compinit
source <(modeldock completion zsh)
```

Completion scripts are also available for Bash, Fish, Elvish and PowerShell. The account switching functions currently support zsh.

### Check the selected identity

By default, `modeldock auth status` queries the provider CLI for each selected managed profile. Codex uses `account/read` with token refresh disabled. Claude uses `auth status --json`. Each query has a 20-second timeout. The result reflects what the CLI reports. It cannot guarantee remote token validity or remaining quota.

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
modeldock auth login codex
modeldock auth login claude
modeldock auth list --ids
modeldock auth switch codex me@example.com
codex
claude
```

Choose an email from `list` or run `modeldock auth switch codex` to select a numbered profile in a terminal. Press Enter to cancel. Scripts must supply an email, ID or `--native`.

The browser flow returns the email after authentication. ModelDock checks it against active profiles for the same provider, ignoring ASCII case. A duplicate leaves the existing selection and profile intact and discards the new local directory. This check does not revoke browser authorization or erase external Keychain entries. The first login for each provider becomes its default unless you explicitly selected native mode. For duplicate emails saved by older versions, use the ID from column four. Use `modeldock help auth switch` for details.

The zsh functions start the installed programs with the latest selection shared across integrated terminals. They forward the argument list and leave the current directory and terminal attached. On Unix, Rust replaces the launcher process with the provider via `exec`. A switch affects the next launch. Already running clients keep their original environment.

### Return to your original login

```zsh
modeldock auth switch codex --native
modeldock auth switch claude --native
```

Native mode uses the original environment. For a single invocation, use `command codex` or `command claude`. Existing aliases and functions take precedence. Check with `whence -v codex claude`. Absolute executable paths, IDE integrations and shells without the functions bypass ModelDock. The compatibility command `modeldock run codex` requires a managed profile.

**Storage boundary.** ModelDock switches the provider's supported configuration directory through `CODEX_HOME` or `CLAUDE_CONFIG_DIR`. This preserves the original files but gives each login its own settings and history. Switching back to native restores the original view. ModelDock does not merge histories, copy tokens between clients or change the CLI binaries. Use ModelDock login and logout for managed profiles so that provider-side account changes do not leave stale metadata. `current` reports the local selection, not a live verification.

### CLI help

Run `modeldock --help` or `modeldock help auth login`. From a source checkout, `cargo run -q -- --help` also works.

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
modeldock auth list codex --signed-out --ids
modeldock auth remove codex PROFILE_ID --signed-out
```

Without `--signed-out`, removal searches active profiles only. The command asks for confirmation and defaults to cancellation. A script must explicitly pass `--yes`. Removing the selected profile uses the same fallback order as logout.
