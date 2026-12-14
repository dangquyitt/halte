# Halte CLI

[Quick start](../README.md) · [Storage and privacy](storage.md) · [Development](development.md)

Use `codex` or `claude` for `<provider>`. For command-specific help, run `halte help` followed by the command, such as `halte help auth remove`.

## Launch and select

| Command | Effect |
| --- | --- |
| `halte codex [args...]` or `halte claude [args...]` | Launch with the saved default |
| `halte --account <email-or-id> <provider> [args...]` | Use a managed account once and skip automatic switching |
| `halte use <provider> <email-or-id>` | Save the default for Halte and its shims |
| `halte use <provider> --native` | Return to the provider’s original environment |
| `halte current [provider]` | Show unique account counts and emails per provider. ● marks the default. Piped output keeps the saved selection format |

```sh
halte codex resume --last
halte claude --remote-control
halte --account=work@example.com claude --resume
```

Everything after the provider name goes to that CLI in order, including `--help`, `--version` and a literal `--`. Use `halte help codex` for the launcher and `halte codex --help` for Codex itself. In managed mode, Halte may prepend a Codex credential-store override to keep authentication in the profile.

On Unix, Halte replaces itself with the provider using `exec`. The provider keeps the working directory, terminal, standard streams and PID. Its exit status or terminating signal goes directly to the caller. A missing provider returns 127. A provider that cannot be executed returns 126.

Local Codex sessions use `--no-daemon` so a shared server cannot reuse an earlier login. This requires a Codex CLI that supports that option. An explicit `--remote` connection uses the server’s account.

### Shims

Run `halte setup` on Unix. It creates two symlinks in `~/.halte/shims` pointing to the installed Halte binary. It adds a marked PATH block to the startup file for zsh, bash, sh or fish. Repeating setup maintains one block. Open a new terminal and run `halte doctor`. Use `command -v codex` and `command -v claude` to check which executables your shell finds first. Aliases, shell functions, absolute paths and IDEs with a different PATH can bypass the shims.

**Space** and `halte use` save a profile ID locally. Each shim reads the current selection, prepares the profile environment and forwards arguments to the original CLI. Running sessions keep their existing environment. Select the system login with `--native`. After upgrading from a release that moved credentials, the account in the original CLI home remains available as the system login.

Halte resolves the provider executable on each launch. After a Homebrew upgrade, reopen the CLI and run `halte doctor` if the command path changed. `codex update`, `claude update` and `claude upgrade` go directly to the provider without preparing a managed profile.

During setup Halte asks each installed CLI for its existing subscription email. It leaves the original credentials in place and preserves your selection. Run `halte setup` again or refresh the picker with **r** after changing the original login outside the shims.

With shims on PATH, `codex login`, `codex login --device-auth`, `claude auth login` and the alias `claude login` sign in to a fresh profile. Halte verifies the email and selects the new account. A failed, cancelled or duplicate login leaves the previous selection intact. Switch to an existing email with `halte use <provider> <email>`. Refresh an already open picker with **r**.

This integration covers subscription sign-ins. API keys, Claude Console, in-session slash commands and direct executable paths bypass it. Use `halte auth logout` for managed accounts so Halte can update the profile list.

Managed profiles [share history](storage.md#shared-history). Only explicit Codex launches through the picker or `halte codex` apply the [session metadata rewrite](storage.md#codex-sessions-from-every-account). A plain shim launch leaves existing transcript contents alone.

### Uninstall

Close sessions using Halte profiles and run `halte uninstall` from your installed copy. It asks for confirmation. **Confirming permanently deletes Halte profiles, private logins, isolated backups, settings, state and caches.** Use `--yes` only when you intend to skip that prompt. It also removes the installed binary, links and recognized shell configuration. Cargo installations use `cargo uninstall` and require Cargo on PATH.

The original Codex and Claude CLIs, their home directories, shared history, external Keychain entries and remote sessions remain. Open a new shell afterward.

In a terminal, `halte current` includes the last known login from each original CLI and checks the CLI if no cached email is available. Press **r** in the picker to refresh after signing in or out externally. Redirected output lists the saved default per provider as TSV. With a single provider it prints just the email or `native`.

## Interactive screen

Run `halte` in a terminal. The cursor (`▸`) and saved default (`●`) can point to different accounts. Each provider starts on its default when available. The quota heading follows the highlighted account. Halte shows cached usage immediately and waits about 400 ms before requesting an update. Moving the cursor leaves your saved default unchanged.

| Key | Action |
|---|---|
| ↑/↓ or k/j | Move within the current provider, wrapping at either end |
| Tab / Shift+Tab or → / ← | Switch to the next / previous provider and restore its highlighted row |
| Enter | Launch once on a signed-in row. On a signed-out or new account row, open sign-in. In dedicated pickers, perform the screen’s action |
| Space | Save the highlighted account for future launches and stay in the picker |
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

The picker discovers the system login in the background. Selecting it saves native mode immediately. Launching a cached system login with Enter waits for identity verification. When signing out of the system account, confirm the proposed Halte default with **y** or cancel with **Esc**. The system CLI stays signed out.

Signing in from Home highlights the account reported by the provider. Press **Enter** to launch it. The dedicated `halte auth login` and `halte auth logout` pickers finish after authentication or logout.

Run `halte use codex` for a dedicated picker where **Enter** saves and closes. Use `halte use` to choose the provider too. Incomplete commands such as `halte auth login`, `halte auth logout` and `halte auth remove codex` open the corresponding action in a terminal.

## Manage logins

| Command | Effect |
| --- | --- |
| `halte auth login <provider> [--link \| --browser]` | Sign in through the provider and save its reported email |
| `halte auth list [provider] [--ids] [--signed-out] [--json]` | List active profiles and the detected system email, or only signed-out profiles with `--signed-out` |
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

Run `halte doctor codex` to check just Codex or `halte doctor` for both providers. The command checks that PATH reaches the Halte links before the provider executables, then checks local metadata, profile directories and storage permissions without creating directories. It exits with code 1 on a failed check.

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
