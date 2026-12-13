# Account storage

Run `modeldock config paths` to locate the [platform directories](development.md#platform-directories) on your machine.

## Profile layout

Each managed profile lives under `accounts/<provider>/<id>/` in the data directory. ModelDock assigns a random ID before login so the directory stays in place when the provider returns the email.

| Entry | Contents |
| --- | --- |
| `account.json` | Email reported by the provider |
| `data/` | Provider settings, local credentials and session history |
| `.signed-out` | Marker created after a successful logout |

ModelDock rejects a second active profile with the same provider and email. Older profiles can still use email-based directory names. If an email matches several profiles, use `modeldock auth list --ids` to select one by ID.

## Account selection

The state file `active/<provider>` contains the selected profile ID or `--native`. Each integrated shell reads the selection on the next launch. Running clients keep their original profile.

ModelDock serializes updates with a per-provider lock. It writes the new selection to a temporary file in the same directory, syncs the file and renames it into place.

## Permissions and credentials

On Unix, ModelDock creates private directories with mode `0700` and metadata and selection files with mode `0600`. These permissions restrict access. They do not encrypt the files.

Codex stores credentials in the profile directory. Claude Code can also use macOS Keychain. [Removing a local profile](cli.md#remove-local-data) deletes its directory and history. It does not revoke remote access or clear external Keychain entries.

## Workspace sharing

On Unix, sharing links an allowlist in each profile's data directory to the default home. Existing local entries move beside data under isolated-* names. Turning sharing off restores those entries. New profiles join on their first managed launch. Shared files survive profile removal. This does not merge private transcripts.

- Codex shares sessions, archived sessions, history and session index, skills, plugins, rules and an existing config.toml. Managed launches point CODEX_SQLITE_HOME to ~/.codex. The CLI credential store stays in file mode for managed profiles.
- Claude shares projects, file history, history.jsonl, skills, plugins, commands, agents and an existing settings.json. Account metadata, credentials and user MCP servers kept in ~/.claude.json remain separate. Project MCP settings remain in the project.

Shared configuration can affect routing, hooks and MCP commands for all linked accounts. An application replacing a symlink with a new file can break sharing. ModelDock refuses to overwrite an existing backup. Close clients and inspect the reported path before retrying.
