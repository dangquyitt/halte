# Developing Halte

[Project overview](../README.md) · [CLI reference](cli.md)

## Rust workspace

The [workspace](../Cargo.toml) separates the application core from its interfaces, so another interface such as a desktop app can reuse the core without the terminal code.

| Package | Layer | Depends on |
|---|---|---|
| [halte-core](../crates/halte-core/src/lib.rs) | Account, selection, quota and sharing rules. [overview.rs](../crates/halte-core/src/overview.rs) gives every interface the same snapshot of accounts and selections. No terminal or UI code. | — |
| [halte-tui](../crates/halte-tui/src/lib.rs) | Full-screen interface built with ratatui. Returns the user's choice instead of touching the shell. | halte-core |
| [halte-cli](../crates/halte-cli/src/main.rs) | The `halte` binary: argument parsing, plain and pretty output, shell integration. Opens the TUI for incomplete commands and carries out its result. | halte-core, halte-tui |

Keep rules in halte-core and presentation in the interface packages. An interface never writes provider or selection files directly.

### Trace a command

Follow `halte use codex --global me@example.com` through these modules.

1. [cli.rs](../crates/halte-cli/src/cli.rs) parses the arguments into `Command::Use`.
2. [commands.rs](../crates/halte-cli/src/commands.rs) handles the CLI options and calls `Accounts::select`.
3. [accounts.rs](../crates/halte-core/src/accounts.rs) holds the provider lock, resolves the email or ID and checks the profile directory.
4. [store.rs](../crates/halte-core/src/store.rs) maps the selection to a file. [storage.rs](../crates/halte-core/src/storage.rs) writes a private temporary file, syncs it and renames it into place.

A successful switch is silent. If two profiles share an email, the library returns an [account error](../crates/halte-core/src/error.rs). The CLI adds a hint on stderr.

```text
error: multiple profiles match this account
help: use the profile ID from 'halte auth list --ids'
```

[output.rs](../crates/halte-cli/src/output.rs) formats account data for stdout. [diagnostics.rs](../crates/halte-cli/src/diagnostics.rs) handles runtime errors, hints and notices on stderr. Clap handles usage errors. Interactive provider commands inherit the terminal and may print their own messages. Never paste raw authentication output into logs.

### Rust style

Follow the [Rust Style Guide](https://doc.rust-lang.org/style-guide/) and use the workspace edition with `cargo fmt`. Where the guides differ, Rust's formatting rules take precedence. We use the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html) for module organization, imports and API readability.

- Keep parent modules small. Put each main type in a matching module, such as `Profile` in [profile.rs](../crates/halte-core/src/profile.rs).
- Group imports from the same module. Qualify calls to helper functions, such as `storage::save`.
- Convert CLI flags into named choices when several booleans would obscure a call. For example, `ListFormat::TsvWithIds` names the output expected from login.
- Return errors from the library. Add command suggestions at the CLI boundary and keep credentials out of diagnostics.

### Documentation and comments

Use `//!` for a crate or module overview and `///` for a public item. Explain observable behavior, side effects and failure conditions. Use an `# Errors` section for fallible operations and link related types with Rustdoc links. Keep examples safe to run without a real provider login. Use `//` inside a function to explain an invariant or a decision that the code alone cannot convey.

```sh
cargo test --doc -p halte-core
RUSTDOCFLAGS="-D warnings -D missing_docs" cargo doc -p halte-core --no-deps
```

### Module names

The workspace uses Rust 2024 and the [module file layout](https://doc.rust-lang.org/reference/items/modules.html#module-source-filenames) where a parent file sits next to a directory of child modules. For example, `auth.rs` declares `mod codex;`, and Rust reads [auth/codex.rs](../crates/halte-core/src/auth/codex.rs). The provider-specific login code lives alongside [auth/claude.rs](../crates/halte-core/src/auth/claude.rs). Both use [auth/process.rs](../crates/halte-core/src/auth/process.rs) to configure child processes.

## Lesson 1 — List profiles

Run this command from the workspace root.

```sh
cargo run --quiet -- auth list
```

Cargo compiles the program and passes everything after `--` to it. Each line contains three tab-separated fields in order: provider, email, and default status (`true` or `false`). The CLI reads profile directories and the default selection for each provider. It does not verify login sessions.

### Platform directories

```sh
cargo run --quiet -- config
```

`halte config` prints the resolved storage directories as tab-separated rows. Both `config` and `auth list` are read-only. Login and global selection automatically create missing directories with Unix permissions of `0700`.

[AppPaths](../crates/halte-core/src/paths.rs) calls `ProjectDirs::from("com", "halte", "Halte")` from the [directories crate](https://docs.rs/directories/6.0.0/directories/struct.ProjectDirs.html).

| Purpose | macOS | Linux default |
|---|---|---|
| Configuration | `~/Library/Application Support/com.halte.Halte` | `~/.config/halte` |
| Data | `~/Library/Application Support/com.halte.Halte` | `~/.local/share/halte` |
| State | `~/Library/Application Support/com.halte.Halte/state` | `~/.local/state/halte` |
| Cache | `~/Library/Caches/com.halte.Halte` | `~/.cache/halte` |

Linux respects XDG environment variables. On macOS, the CLI uses Library directories and leaves existing XDG data in place. The CLI also leaves any repository-local `.halte/` directory untouched.

In Rust, `state_dir()` returns `Option<&Path>`. When it returns `None`, Halte uses `data_local_dir().join("state")`. Calling `to_path_buf()` gives `AppPaths` an owned path that remains valid after the local `ProjectDirs` variable goes out of scope.

Each profile lives under `accounts/<provider>/<id>/` in the data directory. The file `active/<provider>` in the state directory holds the selected ID. The CLI can also list legacy email-named directories.

### Unix pipelines

`auth list` writes rows to stdout. Other tools can format, filter, or count them. When no profiles exist, stdout is empty. Errors go to stderr. Exit codes are 0 for success, 1 for a runtime error, and 2 for invalid arguments.

```sh
cargo build --quiet
./target/debug/halte auth list | column -t
./target/debug/halte auth list codex | cut -f2
./target/debug/halte auth list | awk -F '\t' '$3 == "true" { print $1, $2 }'
./target/debug/halte auth list claude | wc -l
```

The parameter `out: &mut impl Write` accepts a mutable reference to anything that implements the `Write` trait. The CLI passes a locked stdout handle. You can also pass a `Vec<u8>` to capture the output in memory.

### Reading the code

1. [Cargo.toml](../Cargo.toml) defines the workspace. Both packages share `Cargo.lock` and the `target/` build directory.
2. [Clap](../crates/halte-cli/src/cli.rs) parses arguments. The [auth commands](../crates/halte-cli/src/commands/auth.rs) print the results. With no provider filter, it visits Codex first and Claude second.
3. [The account store](../crates/halte-core/src/store.rs) reads directories and returns profile data. A future desktop UI can call the same function and choose how to display the results.

### Understanding the function signature

```rust
pub fn list_profiles(directory: &Path, active_file: &Path) -> io::Result<Vec<Profile>>
```

- `pub` makes the function available to the CLI.
- `&Path` borrows a path for the duration of the call. The caller keeps ownership.
- `Vec<Profile>` is a growable list. Each profile owns an email address as a `String` and stores its default status as a `bool`.
- `io::Result` represents either success with `Ok(profiles)` or failure with `Err(error)`.

The store calls `list_profiles(&self.directory, &self.active)` with borrowed paths and returns the result to the caller. In the CLI, `accounts(provider).list()?` returns the error early if reading the directory fails.

### Exercise

Combine `auth list codex`, `awk`, and `cut` to print only the default Codex email. Check whether an empty profile directory produces a blank line or no output at all.

### Verification

```sh
cargo fmt --all --check
cargo test --workspace --all-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
```

The [profile tests](../crates/halte-core/tests/profiles.rs) and [CLI tests](../crates/halte-cli/tests/paths.rs) use temporary data under `target/`.

See [account storage](storage.md) for the profile layout, selection files and permissions.

## Lesson 2 — Parse a provider

Follow the argument `codex` from the [CLI](../crates/halte-cli/src/main.rs) into the [Provider enum](../crates/halte-core/src/provider.rs).

```sh
cargo run --quiet -- auth list codex
cargo run --quiet -- auth list unknown
echo $?
```

The first command may print nothing if you have no Codex profiles. The second reports an unsupported provider on stderr and exits with status 2.

1. `name.parse::<Provider>()` asks Rust to convert a string into a provider. The type inside `::<...>` tells Rust which implementation of `FromStr` to use.
2. `Provider::ALL.into_iter().find(...)` returns the first exact match as an `Option<Provider>`. Calling `.ok_or(...)` converts a missing match into an error.
3. Clap parses the provider into the optional field of `Auth::List`. Omitting it lists both providers. An invalid name never reaches the filesystem.
4. `as_str()` returns a string literal with a `'static` lifetime. The program can borrow that text for its entire run. Both directory lookup and the `Display` implementation use the same spelling.

### Exercise

Predict the result of `auth list Codex` before running it. Then read the [provider tests](../crates/halte-core/tests/provider.rs) and explain why the input differs from `auth list codex`.

## Lesson 3 — Login and account discovery

Follow [Accounts::login](../crates/halte-core/src/accounts.rs) into [provider process handling](../crates/halte-core/src/auth/process.rs). The provider needs a storage directory before we know the email, so we generate a random ID first. Keeping this path stable also preserves Claude's Keychain association.

- `Command::env` sets a variable for the child process. Codex uses `CODEX_HOME` and Claude uses `CLAUDE_CONFIG_DIR`.
- `status()` lets the login command interact with the terminal. `spawn()` lets Halte read Claude's JSON status through a pipe while enforcing a timeout.
- Codex uses a bidirectional pipe to its [app server](https://learn.chatgpt.com/docs/app-server). Halte initializes the connection and sends `account/read`. The response ID distinguishes replies from unrelated notifications.
- The account directory becomes visible in `auth list` once the metadata file is published. A per-provider file lock serializes changes to the default selection. The lock is released automatically when its file handle leaves scope.

Run `cargo test --test login` to exercise the workflow with [simulated providers](../crates/halte-cli/tests/login.rs). The test runs without network access or personal credentials.

## Lesson 4 — Optional arguments and error propagation

In [Accounts::logout_with_replacement](../crates/halte-core/src/accounts.rs), `selector: Option<&str>` represents both forms of the command. A missing selector means `None`, while an email or ID becomes `Some(value)`. The CLI calls `as_deref()` to borrow the text from its `Option<String>` without copying it.

The `?` after `self.provider.logout(&data)` returns early if the provider fails. Only after success does Halte write the `.signed-out` marker and update the selection. The [integration test](../crates/halte-cli/tests/login.rs) simulates a rejected logout and verifies that the original profile still launches.
