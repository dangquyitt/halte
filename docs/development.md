# Developing Halte

Use Rust 1.89 or newer with the 2024 edition. From the workspace root, build and inspect the CLI without signing in.

```sh
cargo build --locked
./target/debug/halte --help
./target/debug/halte config
```

The debug binary uses the same [storage directories](storage.md#platform-directories) as an installed copy. Use the test fixtures for login, logout and removal scenarios.

## Follow a launch

1. [main.rs](../crates/halte-cli/src/main.rs) handles terminal detection. [cli.rs](../crates/halte-cli/src/cli.rs) separates Halte options from native arguments, and [commands.rs](../crates/halte-cli/src/commands.rs) dispatches the command.
2. The picker handles keys in [app.rs](../crates/halte-tui/src/app.rs) and draws the screen in [view.rs](../crates/halte-tui/src/view.rs). [interactive.rs](../crates/halte-cli/src/interactive.rs) connects picker actions to the CLI.
3. [accounts.rs](../crates/halte-core/src/accounts.rs) resolves the launch account. [shared.rs](../crates/halte-core/src/shared.rs) checks whether automatic switching applies and prepares shared paths.
4. [process.rs](../crates/halte-core/src/auth/process.rs) prepares the environment and launches the provider. On Unix, a direct launch replaces Halte with the provider process.

## Verify a change

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo doc --workspace --no-deps --locked
```

[CLI integration tests](../crates/halte-cli/tests) use a [stand-in provider](../crates/halte-cli/tests/fixtures/provider.sh). Cover argument forwarding in `launch.rs`, account lifecycle in `login.rs` and shared history in `shared.rs`. When changing commands or keys, update the [CLI reference](cli.md) and check the examples in the [README](../README.md).

## Rust conventions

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
