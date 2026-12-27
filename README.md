<div align="center">
  <h1>Halte</h1>
  <p>Switch between your Codex and Claude Code accounts without leaving the official CLIs.</p>
</div>

![Halte switching between accounts, opening a history group and browsing usage by day, week and month](docs/images/halte.gif)

## Features

| Feature | Key in `halte` |
| --- | --- |
| Sign in to several accounts per provider | **a** |
| Choose the account plain `claude` and `codex` launch | **Space** |
| Launch another account once | **Enter** |
| Resume sessions across accounts in a history group | **g** |
| See usage limits of the highlighted account | shown on screen |
| Switch to another account in the group when quota runs out | **t** |
| Count tokens and estimated cost by day, week or month | **u** |

Each account keeps its own login. Your original `~/.claude` and `~/.codex` logins stay untouched.

## Installation

With [mise](https://mise.jdx.dev/getting-started.html) (recommended):

```sh
mise use -g github:dangquyitt/halte
```

Without mise:

```sh
curl -fsSL https://raw.githubusercontent.com/dangquyitt/halte/main/install.sh | sh
```

| Platform | Release archive |
| --- | --- |
| macOS, Apple Silicon | `aarch64-apple-darwin` |
| Linux x86_64 | `x86_64-unknown-linux-gnu` |
| Linux arm64 | `aarch64-unknown-linux-gnu` |

The script verifies the checksum and installs to `~/.local/bin`. Set `HALTE_VERSION=0.1.0` to pin a release or `HALTE_INSTALL_DIR` to change the directory.

## Getting started

1. Add the shims to your shell, then open a new terminal:

   ```sh
   halte setup
   halte doctor
   ```

   Run `halte setup` again after upgrading Halte.

2. Open the interactive screen:

   ```sh
   halte
   ```

3. Use `claude` and `codex` as usual. Each launch uses the default you chose with **Space**.

## Keys

`▸` marks the cursor and `●` the default account.

| Key | Action |
| --- | --- |
| ↑ / ↓ or k / j | Move between accounts |
| Tab / Shift+Tab or ← / → | Switch between Codex and Claude Code |
| Enter | Launch the highlighted account once, or sign in on a signed-out row |
| Space | Make the highlighted account the default |
| a | Sign in to another account in a browser here or with a link for another device |
| o | Sign out the highlighted account |
| D or Delete | Remove the highlighted profile and its private data |
| s | Show or hide signed-out profiles |
| g | Choose a history group. **r** renames a group and **D** deletes an empty one |
| t | Turn automatic switching on or off for the provider |
| u | Tokens and cost. **Tab** changes day, week or month and **Esc** goes back |
| r | Refresh accounts and quota |
| ? | Show every key |
| Esc / q | Go back / quit |

Prefer commands? See the [CLI reference](docs/cli.md).

## Documentation

| Topic | Link |
| --- | --- |
| Every command | [docs/cli.md](docs/cli.md) |
| Quota and automatic switching | [docs/cli.md](docs/cli.md#quota-and-automatic-switching) |
| Tokens and cost | [docs/cli.md](docs/cli.md#tokens-and-cost) |
| Files in `~/.halte` and what accounts share | [docs/storage.md](docs/storage.md) |
| Contributing and development | [CONTRIBUTING.md](CONTRIBUTING.md), [docs/development.md](docs/development.md) |
| Security reports | [SECURITY.md](SECURITY.md) |

## Acknowledgments

- [LiteLLM](https://github.com/BerriAI/litellm) for the public model price list
- [ccusage](https://github.com/ryoppippi/ccusage) for the layout of the usage table

## License

[MIT](LICENSE)
