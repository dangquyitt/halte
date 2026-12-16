<a id="readme-top"></a>

[![Rust][rust-shield]][rust-url]
[![Platform][platform-shield]](#prerequisites)
[![Issues][issues-shield]][issues-url]
[![License][license-shield]](LICENSE)

<br />
<div align="center">
  <h1>Halte</h1>

  <p>
    One station for your AI coding accounts.
    <br />
    Switch between work and personal accounts in the official Codex and Claude Code CLIs.
    <br />
    <br />
    <a href="docs/cli.md"><strong>Explore the docs »</strong></a>
    <br />
    <br />
    <a href="#usage">See It in Action</a>
    &middot;
    <a href="https://github.com/dangquyitt/halte/issues/new?template=bug_report.yml">Report Bug</a>
    &middot;
    <a href="https://github.com/dangquyitt/halte/issues/new?template=feature_request.yml">Request Feature</a>
  </p>
</div>

<details>
  <summary>Table of Contents</summary>
  <ol>
    <li>
      <a href="#about-the-project">About The Project</a>
      <ul>
        <li><a href="#built-with">Built With</a></li>
      </ul>
    </li>
    <li>
      <a href="#getting-started">Getting Started</a>
      <ul>
        <li><a href="#prerequisites">Prerequisites</a></li>
        <li><a href="#installation">Installation</a></li>
        <li><a href="#uninstall">Uninstall</a></li>
      </ul>
    </li>
    <li>
      <a href="#usage">Usage</a>
      <ul>
        <li><a href="#pick-an-account">Pick an account</a></li>
        <li><a href="#switch-from-the-command-line">Switch from the command line</a></li>
        <li><a href="#share-session-history">Share session history</a></li>
        <li><a href="#track-tokens-and-cost">Track tokens and cost</a></li>
        <li><a href="#guides">Guides</a></li>
      </ul>
    </li>
    <li><a href="#roadmap">Roadmap</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#license">License</a></li>
    <li><a href="#contact">Contact</a></li>
    <li><a href="#acknowledgments">Acknowledgments</a></li>
  </ol>
</details>

## About The Project

```text
╭ >_ Codex ──────────────────────────────────────────╮ ╭ ✻ Claude Code ────────────────────────────────────╮
│   ○ personal@example.com                [isolated] │ │   ○ personal@example.com               [isolated] │
│ ▸ ● work@example.com          default · [isolated] │ │   ● work@example.com         default · [isolated] │
│   + sign in a new account                          │ │   + sign in a new account                         │
│ History · isolated                                 │ │ History · isolated                                │
│ Auto-switch off                                    │ │ Auto-switch off                                   │
│ QUOTA · work@example.com  from 1m ago              │ │ QUOTA · work@example.com                          │
│ 5-hour ████░░░░░░░░░░░░░░░░  18%  resets in 1h 59m │ │ 5-hour ██████░░░░░░░░░░░░░  32%  resets in 1h 59m │
│ weekly ████████░░░░░░░░░░░░  41%  resets in 3d 0h  │ │ weekly ██████████░░░░░░░░░  55%  resets in 3d 0h  │
╰───────────────────────── Today · 0 tokens · ~$0.00 ╯ ╰───────────────────── Today · 4.3M tokens · ~$1.13 ╯
```

Run `halte` to pick an account, or launch directly with your usual arguments.

```sh
halte codex resume --last
halte claude --remote-control
```

- **Keep your usual commands.** With the shims on PATH, plain `codex` and `claude` follow the account you selected in Halte.
- **Keep accounts apart.** Each managed account has its own login and session history. Accounts in the same group can resume each other's sessions.
- **See your limits.** Check the quota of each account, and optionally switch within a group when one runs out.
- **See what you spend.** Count tokens and their estimated API cost by day, week or month.

Halte launches the official CLIs and leaves your original logins in place. Running sessions keep their current accounts.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

### Built With

- [![Rust][rust-shield]][rust-url]
- [![Ratatui][ratatui-shield]][ratatui-url]
- [![Clap][clap-shield]][clap-url]

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Getting Started

### Prerequisites

- [Rust and Cargo](https://rustup.rs/) 1.89 or newer, with Cargo's bin directory on your PATH
- [Codex CLI](https://github.com/openai/codex), [Claude Code](https://code.claude.com/docs/en/overview) or both on your PATH

Halte is developed primarily on macOS. Shims and history groups require Unix.

### Installation

1. Clone the repository

   ```sh
   git clone https://github.com/dangquyitt/halte.git
   cd halte
   ```

2. Install the binary

   ```sh
   cargo install --locked --path crates/halte-cli
   ```

3. Add the shims to your shell and sign in

   ```sh
   halte setup
   ```

4. Open a new terminal and check the result

   ```sh
   halte doctor
   ```

Setup updates the shell startup file and offers to create a managed login for each installed provider. If you only use one provider, run `halte doctor codex` or `halte doctor claude`. See [setup and troubleshooting](docs/cli.md#shims).

### Uninstall

Close sessions using Halte's profiles, then run `halte uninstall`. Confirming permanently deletes Halte's managed accounts and private data. The original Codex and Claude installations and their home directories stay in place.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Usage

### Pick an account

Halte only launches managed accounts. Sign in once through Halte, even if you already use the same email in the original CLI. Open `halte` and press **a**, or run the login command for your provider.

```sh
halte auth login codex
halte auth login claude
```

With shims active, `codex login`, `claude auth login` and the shorthand `claude login` do the same. Each successful login becomes the default for that provider.

| In the picker | Action |
| --- | --- |
| ↑ / ↓ | Move between accounts |
| Tab / Shift+Tab or ← / → | Switch providers |
| Enter | Launch once with the highlighted account |
| Space | Save it as the default and stay in the picker |
| a | Sign in to another account |
| t | Toggle auto-switch for the highlighted provider. Only accounts in the same group can switch |
| u | Open the usage table by day, week or month |
| g | Manage history groups. **Space** or **Enter** selects, **r** renames and **D** deletes an empty group |
| r / s | Refresh accounts and quota / toggle signed-out profiles |
| ? / q | Show shortcuts / quit |

### Switch from the command line

Use emails from `halte auth list`. Replace `codex` with `claude` to manage Claude Code.

```sh
halte use codex work@example.com
halte --account personal@example.com codex resume --last
halte current codex   # show the saved default
halte auth list codex # list signed-in accounts and their groups
halte group codex     # show accounts by group
halte quota codex     # show usage limits
```

Place Halte options **before** the provider name. Everything after it goes to the provider. Use `halte help codex` for launcher help and `halte codex --help` for Codex help.

### Share session history

Session history is isolated per managed account by default. To resume across accounts on Unix, press **g** in the picker and choose the same group for each account. Auto-switch stays within that group.

Configure [user settings, MCP servers and tools](docs/storage.md#user-configuration) in the original CLI home. Each profile picks up changes at its next launch.

### Track tokens and cost

```sh
halte usage           # by day
halte usage weekly
halte usage monthly claude
```

```text
┌────────────┬────────┬────────────┬─────────┬─────────┬─────────────┬────────────┬────────────┬────────┐
│ Date       │ Agent  │ Model      │   Input │  Output │ Cache write │ Cache read │     Tokens │   Cost │
├────────────┼────────┼────────────┼─────────┼─────────┼─────────────┼────────────┼────────────┼────────┤
│ 2026-12-14 │ all    │            │  60,000 │  70,000 │     350,000 │ 10,500,000 │ 10,980,000 │  $4.99 │
│            │ claude │ opus-5-5   │  42,000 │  61,000 │     310,000 │  9,800,000 │ 10,213,000 │  $4.90 │
│            │        │ haiku-5-5  │  18,000 │   9,000 │      40,000 │    700,000 │    767,000 │  $0.09 │
├────────────┼────────┼────────────┼─────────┼─────────┼─────────────┼────────────┼────────────┼────────┤
│ 2026-12-15 │ claude │ opus-5-5   │  35,000 │  48,000 │     270,000 │  7,600,000 │  7,953,000 │  $3.97 │
├────────────┼────────┼────────────┼─────────┼─────────┼─────────────┼────────────┼────────────┼────────┤
│ 2026-12-16 │ claude │ sonnet-5-5 │  21,000 │  30,000 │     150,000 │  4,100,000 │  4,301,000 │  $1.13 │
├────────────┼────────┼────────────┼─────────┼─────────┼─────────────┼────────────┼────────────┼────────┤
│ Total      │        │            │ 116,000 │ 148,000 │     770,000 │ 22,200,000 │ 23,234,000 │ $10.09 │
└────────────┴────────┴────────────┴─────────┴─────────┴─────────────┴────────────┴────────────┴────────┘
```

Cost is an estimate at standard API prices. A subscription does not bill these amounts.

### Guides

- [CLI and keyboard reference](docs/cli.md) covers account management, scripting and troubleshooting.
- [Quota and automatic switching](docs/cli.md#quota-and-automatic-switching) explains how to check limits and opt in to switching.
- [Tokens and cost](docs/cli.md#tokens-and-cost) explains how usage is counted and priced.
- [Storage and privacy](docs/storage.md) covers `~/.halte`, the `HALTE_HOME` override, shared files and profile removal.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Roadmap

- [x] Managed accounts and shims for Codex and Claude Code
- [x] History groups and automatic switching
- [x] Tokens and cost by day, week and month
- [ ] Automated checks on Linux
- [ ] Prebuilt releases

See the [open issues](https://github.com/dangquyitt/halte/issues) for proposed features and known problems.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Contributing

Bug reports, ideas and pull requests are welcome. Start with the [contributing guide](CONTRIBUTING.md). The [development guide](docs/development.md) maps the Rust workspace, its tests and conventions.

Report security problems [privately](SECURITY.md).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## License

Distributed under the MIT License. See [LICENSE](LICENSE).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Contact

[@dangquyitt](https://github.com/dangquyitt)

Project link: [https://github.com/dangquyitt/halte](https://github.com/dangquyitt/halte)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Acknowledgments

- [Best-README-Template](https://github.com/othneildrew/Best-README-Template) for the structure of this page
- [LiteLLM](https://github.com/BerriAI/litellm) for the public model price list
- [ccusage](https://github.com/ryoppippi/ccusage) for the layout of the usage table

<p align="right">(<a href="#readme-top">back to top</a>)</p>

[rust-shield]: https://img.shields.io/badge/Rust-1.89+-000000?style=for-the-badge&logo=rust&logoColor=white
[rust-url]: https://www.rust-lang.org/
[platform-shield]: https://img.shields.io/badge/Platform-macOS-555555?style=for-the-badge&logo=apple&logoColor=white
[issues-shield]: https://img.shields.io/badge/Issues-GitHub-555555?style=for-the-badge&logo=github&logoColor=white
[issues-url]: https://github.com/dangquyitt/halte/issues
[license-shield]: https://img.shields.io/badge/License-MIT-555555?style=for-the-badge
[ratatui-shield]: https://img.shields.io/badge/Ratatui-0.30-555555?style=for-the-badge
[ratatui-url]: https://ratatui.rs/
[clap-shield]: https://img.shields.io/badge/Clap-4-555555?style=for-the-badge
[clap-url]: https://docs.rs/clap
