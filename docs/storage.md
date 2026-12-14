# Storage and privacy

Halte manages a login directory for each account. On Unix, accounts share local conversation history and selected settings. Anyone with access to the shared files can read them, regardless of which account is selected.

## Shared history

On every managed launch, Halte links the following paths in the profile’s `data/` directory to the provider’s home. Sharing is always enabled on Unix.

| Provider | Shared paths | Linked only if already present in the provider home |
| --- | --- | --- |
| Codex (`~/.codex`) | `sessions/`, `archived_sessions/`, `history.jsonl`, `session_index.jsonl`, `skills/`, `plugins/`, `rules/` | `config.toml`, `AGENTS.md` |
| Claude Code (`~/.claude`) | `projects/`, `file-history/`, `history.jsonl`, `skills/`, `plugins/`, `commands/`, `agents/`, `plans/`, `output-styles/` | `settings.json`, `CLAUDE.md` |

Codex also uses `~/.codex` for `CODEX_SQLITE_HOME`. Claude account metadata and user MCP servers in `~/.claude.json` stay separate. Project MCP settings stay in the project. Edits to shared configuration can change routing, hooks and commands for managed and native sessions.

### Codex sessions from every account

Codex marks each new session with `"account_scoped":true` in the first line of its rollout file, and `/resume` then lists it only for the user who created it. For explicit Codex launches from the picker or `halte codex`, Halte rewrites that flag to `false` in `~/.codex/sessions/` and `~/.codex/archived_sessions/`, so every account resumes every session from the same history. This is not a documented Codex setting. A Codex update can change the behavior.

Halte replaces each changed file through a temporary copy with the same permissions. A Codex process that still has the session open keeps writing to the replaced file, so its later entries are lost: close a session before you resume it from another account. Halte remembers when it last scanned in `state/codex.sessions` and reads only sessions that changed since. Sessions created outside Halte, for example by the IDE extension, are shared at a later Halte launch of Codex.

When a private entry already exists, Halte moves it beside `data/` as `isolated-<name>` before creating the link. It leaves those transcripts out of the shared history. If an application replaces a link, Halte refuses to overwrite an existing backup. Close clients and inspect both paths before retrying.

## Credentials

Managed launches set `CODEX_HOME` or `CLAUDE_CONFIG_DIR` to the profile’s `data/` directory and filter provider-specific authentication and routing variables. Codex uses file credentials. Claude Code can also use macOS Keychain. Native mode inherits the original environment.

[Shims](cli.md#shims) select the home at launch. Switching leaves each profile’s credentials in place, including the system login.

On Unix, Halte creates private directories with mode `0700` and its metadata and selection files with mode `0600`. These files are unencrypted. Keep credentials, transcripts and raw provider output out of bug reports.

Halte reads a Claude login token only for the [usage request](cli.md#claude-usage) and keeps it in memory. Usage readings and rate-limit timestamps are stored in the cache. The file `state/<provider>.system` holds the email of the system login. These files contain no tokens.

## Halte home

Run `halte config` to see the directories in use. Both configuration and data default to `~/.halte` on macOS and Linux.

```text
~/.halte/
├── config.toml
├── accounts/<provider>/<id>/
│   ├── account.json
│   └── data/
├── state/                    # selections, login metadata and locks
├── cache/<provider>/         # <id>.json, native.json and .backoff files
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

Halte assigns a random ID before login. Look under `accounts/<provider>/<id>/` in the data directory.

| Entry | Contents |
| --- | --- |
| `account.json` | Email reported by the provider |
| `data/` | Private provider files and links to shared files |
| `.signed-out` | Marker created after successful logout |
| `isolated-*` | Private entries moved aside during linking |

Signing out keeps the directory. [Removing a profile](cli.md#sign-out-and-remove-local-data) deletes its private files and backups. The targets of shared links and external Keychain entries survive removal.

## Account selection

The state file `state/<provider>` contains the selected profile ID or `--native`. A one-off `--account` selection applies only to that launch. It leaves the saved selection untouched. Close clients before moving a login since an existing process can refresh credentials in its old directory.

Halte serializes updates with a per-provider lock. It writes the new selection to a temporary file in the same directory, syncs the file and renames it into place.
