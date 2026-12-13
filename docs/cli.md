# Halte CLI

[Quick start](../README.md) · [Storage and privacy](storage.md) · [Development](development.md)

Use `codex` or `claude` for `<provider>`. For command-specific help, run `halte help` followed by the command, such as `halte help auth remove`.

## Launch and select

| Command | Effect |
| --- | --- |
| `halte codex [args...]` or `halte claude [args...]` | Launch with the saved default |
| `halte --account <email-or-id> <provider> [args...]` | Use a managed account once and skip automatic switching |
| `halte use <provider> <email-or-id>` | Set the default for Halte and the local CLI |
| `halte use <provider> --native` | Return to the provider’s original environment |
| `halte current [provider]` | Read saved defaults locally. With one provider, print its email or `native` |

```sh
halte codex resume --last
halte claude --remote-control
halte --account=work@example.com claude --resume
```

Everything after the provider name goes to that CLI in order, including `--help`, `--version` and a literal `--`. Use `halte help codex` for the launcher and `halte codex --help` for Codex itself. In managed mode, Halte may prepend a Codex credential-store override to keep authentication in the profile.

On Unix, Halte replaces itself with the provider using `exec`. The provider keeps the working directory, terminal, standard streams and PID. Its exit status or terminating signal goes directly to the caller. A missing provider returns 127. A provider that cannot be executed returns 126.

**Space** and `halte use` update the local login for future plain `codex` or `claude` launches. Close running clients before switching to avoid conflicts during token refresh. With Codex file storage, Halte keeps the previous login in a managed profile so you can switch back. Claude uses its official login flow and may require browser approval. A previous Claude login that existed only in the local CLI may require a fresh sign-in to switch back.

If Halte cannot read the local CLI identity it warns and saves only the Halte selection. Check the CLI login and repeat the selection to synchronize. Custom provider home variables, API keys or other environment overrides can take precedence. When a new Codex login becomes the first default and the local CLI confirms it is signed out, Halte activates that login automatically. An existing or unverifiable local login is left alone. Adding other profiles, automatic quota switching and one-off launches do not synchronize the local login.

On Unix, [shared history](storage.md#shared-history) lets you resume local conversations across profiles, and Halte [opens Codex sessions to every account](storage.md#codex-sessions-from-every-account) so `/resume` inside Codex lists them all. Providers can still restrict remote access.

## Interactive screen

Run `halte` in a terminal. The cursor (`▸`) and saved default (`●`) can point to different accounts. Each provider starts on its default when available. The quota heading follows the highlighted account. Halte shows cached usage immediately and waits about 400 ms before requesting an update. Moving the cursor leaves your saved default unchanged.

| Key | Action |
|---|---|
| ↑/↓ or k/j | Move within the current provider, wrapping at either end |
| Tab / Shift+Tab or → / ← | Switch to the next / previous provider and restore its highlighted row |
| Enter | Launch once on a signed-in row. On a signed-out or new account row, open sign-in. In dedicated pickers, perform the screen’s action |
| Space | Set the highlighted login for Halte and the local CLI while staying in the picker. Esc cancels a pending Claude browser sign-in |
| a | Add an account: choose a browser on this computer or a link for someone else, then return to the new account in the picker |
| o | Sign out after confirmation (y/N) and return to the picker |
| D or Delete | Remove a saved Halte profile (asks y/N) |
| s | Show or hide signed-out profiles |
| r | Refresh accounts and usage. Repeated requests are limited to once every five seconds and provider cache and backoff rules still apply |
| e | When the same email has two logins, expand or collapse the CLI and Halte rows |
| ? | Show all keys |
| Esc | Close the key list, cancel, or quit |
| q | Quit |
| Ctrl+C | Interrupt Halte and return exit code 130 |

The picker discovers existing CLI logins without copying credentials. When signing out of the local CLI, the confirmation shows the proposed replacement. Halte prefers your saved managed default, then the first other active email in sorted order. Press **y** to sign out and activate that account or **Esc** to cancel. If no other account exists, the CLI stays signed out.

### Automatic login sync

When Codex confirms it is signed out, Halte activates the first Codex login, including after all accounts have signed out. Opening the home picker or pressing **r** also activates an existing saved Codex default if the local CLI is empty. An existing local login is left alone. To deliberately change accounts, use **Space** or `halte use`.

- **Codex on macOS and Linux** moves the private login file into the standard Codex home and verifies the email. The old profile remains under **s** with its local data. This requires file-backed authentication on the same filesystem.
- **Claude Code** opens the official sign-in flow with the email filled in. Finish signing in with that account. The managed session remains independent. Use **e** to see both logins.

After success, both direct and Halte launches use the local login. `halte current codex` reports `native`. Synchronization leaves shell settings, executables and environment overrides unchanged. If synchronization fails after logout, the old CLI session is already signed out. Check the local login before retrying.

Signing in from Home highlights the account reported by the provider. Press **Enter** to launch it. The dedicated `halte auth login` and `halte auth logout` pickers finish after authentication or logout.

Run `halte use codex` for a dedicated picker where **Enter** saves and closes. Use `halte use` to choose the provider too. Incomplete commands such as `halte auth login`, `halte auth logout` and `halte auth remove codex` open the corresponding action in a terminal.

## Manage logins

| Command | Effect |
| --- | --- |
| `halte auth login <provider> [--link \| --browser]` | Sign in through the provider and save its reported email |
| `halte auth list [provider] [--ids] [--signed-out] [--json]` | List active profiles, or only signed-out profiles with `--signed-out` |
| `halte auth status [provider] [--local] [--json]` | Check the selected identity for one or both providers |
| `halte auth logout <provider> [email-or-id]` | Sign out the specified profile or the selected managed account |
| `halte auth remove <provider> <email-or-id> [--signed-out] [--yes]` | Permanently delete one local profile |

### Sign in from another device or person

`--link` signs in without a browser on this computer, for example over SSH or when someone else owns the account. Halte uses it automatically in an SSH session; pass `--browser` to force the local browser.

| Provider | What Halte runs | What you send | How it finishes |
| --- | --- | --- | --- |
| Codex | `codex login --device-auth` | The link and the one-time code it prints | On its own, once they approve on their device |
| Claude Code | `claude auth login --claudeai` without opening a browser | The link it prints | They sign in and send back the code its last page shows. Paste it here |

Whoever signs in gives this computer access to their account. Only enter a code or approve a link you started yourself.

Use the system login for an account already signed in through the native CLI. Halte rejects duplicate emails it detects for the same provider. The first managed login becomes the default unless you explicitly chose `--native`. For ambiguous emails, pass the ID from `halte auth list --ids`.

### Check the selected identity

By default, `halte auth status` queries the provider CLI for each selected managed profile. Codex uses `account/read` with token refresh disabled. Claude uses `auth status --json`. Each query has a 20-second timeout. The result reflects what the CLI reports. It cannot guarantee remote token validity or remaining quota.

Use `--local` to read the selection without starting a provider. A failed live check returns exit code 1 after reporting all providers.

| Status | Meaning |
|---|---|
| `signed_in` | The provider reports the expected email |
| `native` | No managed profile is selected, so the native environment was skipped |
| `signed_out` | The provider reports no account |
| `mismatch` | The provider reports a different email |
| `unavailable` | Halte could not read the profile or query its provider |

### Sign out and remove local data

Halte runs `codex logout` or `claude auth logout` with the selected profile directory. A successful logout hides the profile from the default listing, switching, and launching. Halte preserves the local directory and session files. Signing in again creates a fresh profile.

If you sign out the default, the first remaining profile for that provider becomes the default, ordered by email and then ID. With no profiles left, direct CLI commands return to the original native environment. Signing out another profile leaves the current selection unchanged.

Close clients using the profile before removal. **Removal permanently deletes private files, including any `isolated-*` backups.** Shared history survives. Removal alone does not sign out the remote account or clear external Keychain entries.

To sign out first and then delete the retained profile, replace `PROFILE_ID` with the ID from the listing.

```sh
halte auth logout codex work@example.com
halte auth list codex --signed-out --ids
halte auth remove codex PROFILE_ID --signed-out
```

Without `--signed-out`, removal searches active profiles only. The command asks for confirmation and defaults to cancellation. A script must explicitly pass `--yes`. Removing the selected profile uses the same fallback order as logout.

## Quota and automatic switching

`halte quota [provider] [--json]` reports usage for the current selection, including the system login. Reset times are Unix seconds. Codex reads limits through its app server. The interactive screen shows the last reading immediately and refreshes it in the background.

### Claude usage

Claude Code has no public usage API. `halte quota claude` and the interactive screen ask Anthropic's OAuth usage endpoint (`api.anthropic.com/api/oauth/usage`), the one Claude Code's `/usage` view relies on. This endpoint is **undocumented** and may change or stop working. Halte reads the Claude login token for one request and never stores or logs it:

- from `<config dir>/.credentials.json` when it exists, otherwise
- on macOS from the Keychain item `Claude Code-credentials` for the system login, or `Claude Code-credentials-<first 8 hex digits of sha256(config dir)>` for a Halte profile. macOS asks once whether `security` may read it.

Halte never refreshes the token, because that would rotate the login Claude Code itself uses. An expired token reports "open Claude once" instead. A reading younger than 10 minutes is reused without a request. After a 429 response Halte waits for `Retry-After`, 15 minutes by default, before asking again.

### Record Claude usage

A status line reading counts as fresh too and saves a request. With `halte` on PATH, merge this field into Claude settings if you have no existing [status line](https://code.claude.com/docs/en/statusline). Launch `halte claude` with a managed account.

```json
{"statusLine":{"type":"command","command":"halte quota claude --record"}}
```

The recorder reads JSON on stdin and prints usage for the running profile, even if you changed the default in another terminal. It stores usage windows and the observation time. Readings older than 15 minutes or past reset are ignored. If you already have a status line script, send a copy of its input to the recorder and redirect its output to preserve your display.

### Enable switching

Run `halte auto` to inspect both providers. Switching is opt-in for each provider.

```sh
halte quota codex --json
halte auto codex on
halte codex resume --last
halte auto codex off
```

Halte checks the selected managed account on a launch with no arguments or with one of these first arguments.

| Provider | First argument |
| --- | --- |
| Codex | `resume`, `exec`, `fork` |
| Claude Code | `--continue`, `-c`, `--resume`, `-r`, `--print`, `-p` |

Switching never makes network requests for Claude. It uses only readings younger than 15 minutes, from either source. If a window reaches 100%, Halte checks other active profiles in email order. It **saves a new default** when it finds a verified account with available quota in every reported window. Without enough evidence it keeps the selection. Use `--account` to pin a conversation to a specific account. Halte never interrupts or retries a running session.

## Diagnostics and completion

`halte config [--json]` prints [storage paths](storage.md#platform-directories) without creating them. `halte --version` prints the installed version.

Run `halte doctor codex` to check just Codex or `halte doctor` for both providers. The command checks executable files on PATH, local metadata, profile directories and storage permissions without creating directories. It exits with code 1 on a failed check.

For completion in the current zsh session, initialize completion once if needed, then source the generated script.

```zsh
autoload -Uz compinit && compinit
source <(halte completion zsh)
```

Completion scripts are also available for Bash, Fish, Elvish and PowerShell.

## Scripting

With no command, Halte shows help when stdin or stderr is outside a terminal. Supply required arguments in scripts and use `--yes` only for intentional deletion. Menus and errors go to stderr. Set `NO_COLOR=1` to disable colors.

Use `--json` on `auth list`, `auth status`, `config` and `quota` for structured output. Piped `auth list` writes tab-separated provider, email and default flag, with an optional fourth ID column via `--ids`. Piped live `auth status` writes provider, stored email (or `-`) and status.

Halte returns 0 on success, 1 on runtime failure and 2 for invalid arguments. Launched providers return their own exit status.
