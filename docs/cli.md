# Halte CLI

[Quick start](../README.md) · [Storage and privacy](storage.md) · [Development](development.md)

Use `codex` or `claude` for `<provider>`. For command-specific help, run `halte help` followed by the command, such as `halte help auth remove`.

## Launch and select

| Command | Effect |
| --- | --- |
| `halte codex [args...]` or `halte claude [args...]` | Launch with the saved default |
| `halte --account <email-or-id> <provider> [args...]` | Use a managed account once and skip automatic switching |
| `halte use <provider> <email-or-id>` | Save the default for Halte and its shims |
| `halte current [provider] [--json]` | Show the saved default without starting a provider |

```sh
halte codex resume --last
halte claude --remote-control
halte --account=work@example.com claude --resume
```

Everything after the provider name goes to that CLI in order, including `--help`, `--version` and a literal `--`. Use `halte help codex` for the launcher and `halte codex --help` for Codex itself. In managed mode, Halte may prepend a Codex credential-store override to keep authentication in the profile.

On Unix, Halte replaces itself with the provider using `exec`. The provider keeps the working directory, terminal, standard streams and PID. Its exit status or terminating signal goes directly to the caller. A missing provider returns 127. A provider that cannot be executed returns 126.

Local Codex sessions use `--no-daemon` so a shared server cannot reuse an earlier login. This requires a Codex CLI that supports that option. An explicit `--remote` connection uses the server’s account.

### Shims

Run `halte setup` on Unix. It creates two symlinks in `~/.halte/shims` by default, pointing to the `halte` command on your PATH, so they keep working after a package manager upgrades Halte. Run setup again if `halte doctor` reports an incorrect link. It adds a marked PATH block to the startup file for zsh, bash, sh or fish. For bash that is `.bashrc`, or on macOS the first of `.bash_profile`, `.bash_login` and `.profile` that exists. Repeating setup maintains one block. Open a new terminal and run `halte doctor`. Use `command -v codex` and `command -v claude` to check which executables your shell finds first. Aliases, shell functions, absolute paths and IDEs with a different PATH can bypass the shims.

**Space** and `halte use` save a profile ID locally. Each shim reads the current selection, prepares the profile environment and forwards arguments to the original CLI. Running sessions keep their existing environment.

Halte resolves the provider executable on each launch. After a Homebrew upgrade, reopen the CLI and run `halte doctor` if the command path changed. `codex update`, `claude update` and `claude upgrade` go directly to the provider without preparing a managed profile.

Interactive setup offers sign-in for each installed provider without a managed profile. Halte can display the original CLI email during setup. It leaves that login alone. Answer **y** to create a separate managed profile, or press Enter to skip. Non-interactive setup prints a sign-in command and never opens a login flow.

With shims on PATH, `codex login`, `codex login --device-auth`, `claude auth login` and the alias `claude login` sign in to a fresh profile. Halte verifies the email and selects the new account. A failed, cancelled or duplicate login leaves the previous selection intact and its files are removed. Accounts that are already signed in keep launching while a login waits for the browser. Switch to an existing email with `halte use <provider> <email>`. Refresh an already open picker with **r**.

This integration covers subscription sign-ins. API keys, Claude Console, in-session slash commands and direct executable paths bypass it. Through the shims, `codex logout` and `claude auth logout` update Halte just like `halte auth logout`. A failed logout keeps the saved selection.

## Session history

Managed profiles start **isolated**. On Unix, give accounts under the same provider the same group name to resume each other's local sessions. Press **g** on a managed account in the home screen. Use ↑/↓ to choose **Isolated**, an existing group or **Create new group**. Press **Space** or **Enter** to confirm or **Esc** to go back. The dot marks the current choice. The group picker counts all members. Home shows only signed-in members for auto-switch.

Highlight a group and press **r** to edit its name, then **Space** or **Enter** to save or **Esc** to cancel. Renaming preserves members and history. **D** or **Delete** asks to permanently erase an empty group and its history. Press **y** to confirm. Move every member out first. Use **s** on Home to show signed-out profiles, then **g** → **Isolated** to detach them. For scripts, use their ID from `halte auth list --signed-out --ids` with `--leave`. The delete command accepts `--yes` to skip confirmation. It always checks membership.

Close sessions before changing groups. The change takes effect at the next launch. Use 1–32 lowercase ASCII letters, digits, underscores or hyphens. An email or profile ID selects the account.

```sh
halte group
halte group codex
halte group codex a@example.com
halte group codex a@example.com work
halte group codex b@example.com work
halte --account b@example.com codex resume --last
halte group codex b@example.com --leave
halte group claude a@example.com work
halte group rename codex work team
halte group codex a@example.com --leave
halte group delete codex team
```

The first two commands list groups, including empty ones and signed-out members. Supply an email or ID to inspect one account. Adding a group name replaces its previous membership. Use `--leave` to return to isolated history. Switching groups leaves transcripts in place. See [storage and privacy](storage.md#session-history) for what remains shared and how Codex resume works.

## Uninstall

Close sessions using Halte profiles and run `halte uninstall` from your installed copy. It asks for confirmation. **Confirming permanently deletes Halte profiles, private logins, isolated and group histories, settings, state and caches.** Use `--yes` only when you intend to skip that prompt. It also removes the installed binary, links and recognized shell configuration. Cargo installations use `cargo uninstall` and require Cargo on PATH.

The original Codex and Claude CLIs, their home directories, native history, external Keychain entries and remote sessions remain. Open a new shell afterward.

Use `halte auth list` for all active profiles and `halte current` for defaults. Piped output lists the saved default per provider as TSV. For one provider it prints the email or `unselected`. An old Native selection is treated as unselected. Use `halte use <provider>` to choose a profile or `halte auth login <provider>` to create one.

## Interactive screen

Run `halte` in a terminal. The cursor (`▸`) and saved default (`●`) can point to different accounts. Each provider starts on its default when available. The quota heading follows the highlighted account. Halte shows cached usage and starts a background check immediately on open or manual refresh (`r`). When you move between accounts, Halte waits about 400 ms before checking the highlighted account. Moving the cursor leaves your saved default unchanged.

| Key | Action |
|---|---|
| ↑/↓ or k/j | Move within the current provider, wrapping at either end |
| Tab / Shift+Tab or → / ← | Switch to the next / previous provider and restore its highlighted row |
| Enter | Launch the highlighted account once without auto-switching. On a signed-out or new account row, open sign-in. In dedicated pickers, perform the screen’s action |
| Space | Save the highlighted account for future launches and stay in the picker |
| a | Add an account: choose a browser on this computer or a link for someone else, then return to the new account in the picker |
| o | Sign out after confirmation (y/N) and return to the picker |
| D or Delete | Remove a saved Halte profile (asks y/N) |
| s | Show or hide signed-out profiles |
| t | Toggle auto-switch for the highlighted provider. Only accounts in the same group can switch |
| u | Open the usage table by day, week or month |
| g | Manage history groups. **Space** or **Enter** selects, **r** renames and **D** deletes an empty group |
| r | Refresh accounts and usage. Repeated requests are limited to once every five seconds and provider cache and backoff rules still apply |
| ? | Show all keys |
| Esc | Close the key list, cancel, or quit |
| q | Quit |
| Ctrl+C | Interrupt Halte and return exit code 130 |


Signing in from Home highlights the account reported by the provider. Press **Enter** to launch it. The dedicated `halte auth login` and `halte auth logout` pickers finish after authentication or logout.

Run `halte use codex` for a dedicated picker where **Enter** saves and closes. Use `halte use` to choose the provider too. Incomplete commands such as `halte auth login`, `halte auth logout` and `halte auth remove codex` open the corresponding action in a terminal.

## Manage logins

| Command | Effect |
| --- | --- |
| `halte auth login <provider> [--link \| --browser]` | Sign in through the provider and save its reported email |
| `halte auth list [provider] [--ids] [--signed-out] [--json]` | List active profiles, or only signed-out profiles with `--signed-out` |
| `halte auth status [provider] [--json]` | Check the selected identity for one or both providers |
| `halte auth logout <provider> [email-or-id]` | Sign out the specified profile or the selected managed account |
| `halte auth remove <provider> <email-or-id> [--signed-out] [--yes]` | Permanently delete one local profile |

### Sign in from another device or person

`--link` signs in without a browser on this computer, for example over SSH or when someone else owns the account. Halte uses it automatically in an SSH session; pass `--browser` to force the local browser.

| Provider | What Halte runs | What you send | How it finishes |
| --- | --- | --- | --- |
| Codex | `codex login --device-auth` | The link and the one-time code it prints | On its own, once they approve on their device |
| Claude Code | `claude auth login --claudeai` without opening a browser | The link it prints | They sign in and send back the code its last page shows. Paste it here |

Whoever signs in gives this computer access to their account. Only enter a code or approve a link you started yourself.

You can sign in with the same email as your original CLI. Halte rejects duplicate active managed emails for the same provider. Each successful login sets the new default for that provider. For ambiguous emails, pass the ID from `halte auth list --ids`.

### Check the selected identity

By default, `halte auth status` queries the provider CLI for each selected managed profile. Codex uses `account/read` with token refresh disabled. Claude uses `auth status --json`. Each query has a 20-second timeout. The result reflects what the CLI reports. It cannot guarantee remote token validity or remaining quota.

Use `halte current [provider] [--json]` to read the selection without starting a provider. A failed live check returns exit code 1 after reporting all providers.

| Status | Meaning |
|---|---|
| `signed_in` | The provider reports the expected email |
| `unselected` | No managed profile is selected |
| `signed_out` | The provider reports no account |
| `mismatch` | The provider reports a different email |
| `unavailable` | Halte could not read the profile or query its provider |

### Sign out and remove local data

Halte runs `codex logout` or `claude auth logout` with the selected profile directory. A successful logout hides the profile from the default listing, switching, and launching. Halte preserves the local directory and session files. Signing in again creates a fresh profile.

If you sign out the default, the first remaining profile for that provider becomes the default, ordered by email and then ID. With no profiles left, launches through Halte and its shims require a new login. Signing out another profile leaves the current selection unchanged.

Close clients using the profile before removal. **Removal permanently deletes private files and isolated history.** Group history survives. Removal alone does not sign out the remote account or clear external Keychain entries.

To sign out first and then delete the retained profile, replace `PROFILE_ID` with the ID from the listing.

```sh
halte auth logout codex work@example.com
halte auth list codex --signed-out --ids
halte auth remove codex PROFILE_ID --signed-out
```

Without `--signed-out`, removal searches active profiles only. The command asks for confirmation and defaults to cancellation. A script must explicitly pass `--yes`. Removing the selected profile uses the same fallback order as logout.

## Tokens and cost

`halte usage` shows a table of the tokens used each day and what they would cost at standard API list prices. Each date lists its models, with a subtotal when there are several.

| Command | Rows |
| --- | --- |
| `halte usage` or `halte usage daily` | One group per day |
| `halte usage weekly` | One group per week, named after its Monday |
| `halte usage monthly` | One group per month |

Add a provider to show only that one. Reports cover every transcript still on this computer. Use `--today`, `--week` or `--month` to count only from midnight, Monday or the first of the month, for example `halte usage daily --week`. Dates follow the computer’s time zone.

Usage includes the original CLI, every managed profile and every history group, without splitting them by account. No usage data leaves the computer.

- **Tokens** include input, cache reads, cache writes and output. Repeated transcript lines count once.
- **Cost is an estimate.** A subscription does not bill these amounts. Halte downloads the public [LiteLLM price list](https://github.com/BerriAI/litellm/blob/main/model_prices_and_context_window.json) once a day and saves the Claude and GPT prices in `cache/prices.json`. If the download fails, it keeps the saved prices and tries again after an hour. Built-in prices cover the first offline run and models missing from LiteLLM. Codex fast, ultrafast and flex turns use their own rates. `codex-auto-review` does not reveal its model, so Halte prices it as GPT-5.6 Luna, or GPT-5.4 before 2026-07-30. Models without a known price count toward tokens and are named below the table.
- **Only transcripts still on disk count.** Claude Code deletes old transcripts after its `cleanupPeriodDays` setting, so raise it to see older usage. Removing a profile deletes its isolated history.

Narrow terminals show short counts such as `13.8M` and then leave out columns. `--json` always has exact counts, with the rows under `details`, and counts files and folders it cannot read in `unreadable_files`. Other reports show a note when totals are incomplete. Piped output is tab-separated provider, date, model, input, output, cache write, cache read, total tokens and USD. USD is empty for a model without a known price.

In the interactive screen, the bottom edge of each provider card shows the total for today. It updates every minute and on **r**. The `~` marks an estimate, and models without a known price are left out of it.

Press **u** to open the full table, with the latest date first. **tab** switches between days, weeks and months, and **←→** between providers. Scroll with **↑↓**, **PgUp**, **PgDn**, **Home** and **End** while the column names and the total stay in place. The table keeps its size in every view. **esc** returns to the accounts.

## Quota and automatic switching

`halte quota [provider] [--json]` reports usage for the selected managed profile. Reset times are Unix seconds. Codex reads limits through its app server. The interactive screen shows the last reading immediately and refreshes it in the background.

### Claude usage

Claude Code has no public usage API. `halte quota claude` and the interactive screen ask Anthropic's OAuth usage endpoint (`api.anthropic.com/api/oauth/usage`), the one Claude Code's `/usage` view relies on. This endpoint is **undocumented** and may change or stop working. Halte reads the Claude login token for one request and never stores or logs it:

- from `<config dir>/.credentials.json` when it exists, otherwise
- on macOS from the Keychain item `Claude Code-credentials-<first 8 hex digits of sha256(config dir)>` for the selected profile. macOS asks once whether `security` may read it.

Halte never refreshes the token, because that would rotate the login Claude Code itself uses. An expired token reports "open Claude once" instead. A reading younger than 10 minutes is reused without a request. After a 429 response Halte waits for `Retry-After`, 15 minutes by default, before asking again.

### Record Claude usage

A status line reading counts as fresh too and saves a request. With `halte` on PATH, merge this field into Claude settings if you have no existing [status line](https://code.claude.com/docs/en/statusline). Launch `halte claude` with a managed account.

```json
{"statusLine":{"type":"command","command":"halte quota claude --record"}}
```

The recorder reads JSON on stdin and prints usage for the running profile, even if you changed the default in another terminal. It stores usage windows and the observation time. Readings older than 15 minutes or past reset are ignored. If you already have a status line script, send a copy of its input to the recorder and redirect its output to preserve your display.

### Enable switching

Run `halte auto` to inspect both providers. Switching is opt-in for each provider. Only members of the same [history group](#session-history) can switch automatically. Isolated accounts always keep their selection.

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

Switching never makes network requests for Claude. It uses only readings younger than 15 minutes, from either source. If a window reaches 100%, Halte checks other active profiles in the same group in email order. It **saves a new default** when it finds a verified account with available quota in every reported window. Without enough evidence it keeps the selection. Use `--account` to pin a conversation to a specific account. Halte never interrupts or retries a running session.

## Diagnostics and completion

`halte doctor --json` reports `paths`, `checks` and `ok` even when a failed check causes a nonzero exit. `halte doctor --paths [--json]` prints [storage paths](storage.md#halte-home) without creating directories. `halte --version` prints the installed version.

Run `halte doctor codex` to check just Codex or `halte doctor` for both providers. The command checks that PATH reaches the Halte links before the provider executables, then checks local metadata, profile directories and storage permissions. It exits with code 1 on a failed check.

For completion in the current zsh session, initialize completion once if needed, then source the generated script.

```zsh
autoload -Uz compinit && compinit
source <(halte completion zsh)
```

Completion scripts are also available for Bash, Fish, Elvish and PowerShell.

## Scripting

With no command, Halte shows help when stdin or stderr is outside a terminal. Supply required arguments in scripts and use `--yes` only for intentional deletion. Menus and errors go to stderr. Set `NO_COLOR=1` to disable colors.

Use `--json` on `auth list`, `auth status`, `current`, `doctor`, `quota` and `usage` for structured output. Piped `auth list` writes tab-separated provider, email and default flag, optional ID via `--ids`, then group name or `Isolated`. JSON represents isolated membership as `"group": null`. Piped live `auth status` writes provider, stored email (or `-`) and status.

Halte returns 0 on success, 1 on runtime failure and 2 for invalid arguments. Launched providers return their own exit status.
