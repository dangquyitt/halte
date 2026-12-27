# Storage and privacy

## Session history

Each managed account starts with private history. Signing in again with an email whose earlier profile was signed out joins the group that profile used last. On Unix, [join a group](cli.md#session-history) to resume conversations across accounts of the same provider. Group data lives in `accounts/<provider>/groups/<name>/`. Anyone who joins a group can read its existing history. Groups organize local files and do not enforce OS access control.

**Close running sessions before changing groups or resuming from another account.** At launch Halte points history links at the selected directory. Changing membership leaves all existing conversations in place. There is no migration or backup. Older versions used the native home for history. Those sessions remain available through the native CLI. If a real file or directory blocks a history link, Halte stops and shows its path.

### User configuration

On Unix, configure [Codex](https://developers.openai.com/codex/config-basic/) in `~/.codex` and [Claude Code](https://code.claude.com/docs/en/settings) in `~/.claude`. Halte refreshes each profile at its next managed launch. Both isolated and grouped accounts inherit user settings. Project configuration stays in the project.

| Provider | Isolated or grouped history | Shared directories | Files copied into each profile |
| --- | --- | --- | --- |
| Codex | `sessions/`, `archived_sessions/`, `history.jsonl`, `session_index.jsonl`, SQLite home | `skills/`, `plugins/`, `rules/`, `agents/`, `hooks/`, `prompts/` | `config.toml`, `AGENTS.md`, `AGENTS.override.md`, `hooks.json` |
| Claude Code | `projects/`, `file-history/`, `history.jsonl`, `plans/` | `skills/`, `plugins/`, `commands/`, `agents/`, `output-styles/`, `rules/`, `hooks/` | `settings.json`, `CLAUDE.md`, user MCP servers |

- **Settings flow from the original CLI to the profile.** Halte replaces its previous settings file links with private copies. It tracks imported values by hash in `inherited-*.hashes` beside the profile's `data/` directory. Updates and removals propagate while the imported value remains unchanged. A private edit takes precedence. To inherit a setting again, remove the override from the profile.
- **Overrides apply per top-level key** in `config.toml` and `settings.json`. A nested table such as Codex's `mcp_servers` counts as one key. Instructions and Codex's [hooks.json](https://developers.openai.com/codex/hooks/) are each tracked as a complete file. Merging settings can reformat a profile's private copy. Halte keeps Codex file authentication and excludes Claude's `apiKeyHelper` and known login and routing environment variables from imported settings.
- **Claude user MCP servers** sync individually by name from the top-level `mcpServers` in [`~/.claude.json`](https://code.claude.com/docs/en/mcp). Halte leaves the profile's other metadata alone. Server definitions include any embedded headers or environment values. Only put credentials intended for all profiles in shared configuration.
- **Shared directories use symlinks.** When the profile already has a directory, Halte links missing entries and keeps existing ones. Edits inside linked tools, rules and hook scripts affect the original files. A hook script still needs a hook definition in the CLI settings.

### Resume within a group

Members of a group see each other's sessions. Halte leaves transcripts unchanged.

| Command | What happens |
| --- | --- |
| `claude --resume`, `claude --continue` | Claude Code lists every member's sessions. For a session another account started, it asks first and offers **Copy to <account> and continue** |
| `codex resume <id>` | Codex resumes any session in the group by ID |
| `codex resume --last` | Runs unchanged when the group's latest session in this folder is the account's own. Otherwise Halte runs `codex resume <id>` for it |
| `codex resume` | Runs unchanged when Codex already lists every session in this folder. Otherwise Halte shows the group's sessions and runs `codex resume <id>` for the one you pick |

Add `--all` to either command to include every folder. Codex only lists sessions the current ChatGPT account started, so Halte asks `codex app-server` for the group's sessions (`thread/list` with `currentAccountOnly: false`) and compares them with the ones Codex lists itself. Halte's picker uses the Codex picker's keys: type to search, Enter resumes, Esc clears the search or starts a new session, and Ctrl-C quits.

Halte runs the Codex command unchanged when the list fails or finds nothing, without a terminal, and with options that change where sessions come from, such as `--remote`, `--cd`, `--profile` or `--include-non-interactive`.

## Credentials

Managed launches set `CODEX_HOME` or `CLAUDE_CONFIG_DIR` to the profile’s `data/` directory and filter provider-specific authentication and routing variables. Codex uses file credentials. Claude Code can also use macOS Keychain. Halte never uses the original login for managed launches.

[Shims](cli.md#shims) select the home at launch. Switching leaves each profile’s credentials in place, including the system login.

On Unix, Halte creates private directories with mode `0700` and its metadata and selection files with mode `0600`. These files are unencrypted. Keep credentials, transcripts and raw provider output out of bug reports.

Halte reads a Claude login token only for the [usage request](cli.md#claude-usage) and keeps it in memory. Usage readings and rate-limit timestamps are stored in the cache. Cache files contain no tokens.

## Halte home

Run `halte doctor --paths` to see the directories in use. Both configuration and data default to `~/.halte` on macOS and Linux.

```text
~/.halte/
├── config.toml
├── accounts/<provider>/<id>/
│   ├── account.json
│   └── data/
├── state/                    # selections and locks
├── cache/<provider>/         # <id>.json and .backoff files
├── cache/prices.json         # model prices for halte usage
└── shims/                    # codex and claude launchers
```

Use `halte auto codex on` or `halte auto claude on` to change the defaults in `config.toml`.

```toml
[auto]
codex = false
claude = false
```

The provider homes `~/.codex` and `~/.claude` stay in place.

For a separate store, export `HALTE_HOME` as an absolute path to an empty dedicated directory before running `halte setup`. Keep the export in your shell startup file above the Halte block.

## Profile layout

Halte assigns a random ID before login. If Halte is killed during a login, the next login for that provider removes the leftover directory unless it could hold history. Look under `accounts/<provider>/<id>/` in the data directory.

| Entry | Contents |
| --- | --- |
| `account.json` | Email reported by the provider |
| `data/` | Private provider files and links to shared files |
| `.signed-out` | Marker created after successful logout |
| `history/` | Isolated history on Unix |
| `history-group` | Group name when grouped |

Signing out keeps the directory. [Removing a profile](cli.md#sign-out-and-remove-local-data) deletes its private files and isolated history. Group history and external Keychain entries survive profile removal.

## Account selection

The state file `state/<provider>` contains the selected profile ID. A one-off `--account` selection applies only to that launch. It leaves the saved selection untouched. Close clients before moving a login since an existing process can refresh credentials in its old directory.

Halte serializes updates with a per-provider lock. It writes the new selection to a temporary file in the same directory, syncs the file and renames it into place.
