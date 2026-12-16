# Contributing to Halte

Thanks for helping. Bug reports, ideas, documentation fixes and code are all welcome.

## Report a problem or suggest a feature

[Open an issue](https://github.com/dangquyitt/halte/issues/new/choose) and fill in the form. Remove emails, tokens and conversation text first. Report security problems [privately](SECURITY.md).

## Change the code

For anything larger than a small fix, open an issue first so we can agree on the approach.

1. Fork the repository and clone your fork.
2. Create a branch, such as `fix/usage-total` or `feat/export`.
3. Make the change. The [development guide](docs/development.md) shows where things are and how to build.
4. Add a test that fails without your change.
5. Run the [checks](docs/development.md#verify-a-change).
6. Commit with a short message that starts with the kind of change, such as `fix: count reused sessions once`. Common kinds are `feat`, `fix`, `docs`, `test` and `refactor`.
7. Open a pull request and fill in the template.

Keep each pull request to one topic. It is easier to review and to undo.

## Keep upgrades safe

People keep logins and history in `~/.halte` and use Halte in scripts. A new version must read the files written by earlier versions. Commands, flags, JSON fields and the order of piped columns should stay the same. Add new ones instead of changing or removing them.

## License

Contributions are released under the [MIT License](LICENSE).
