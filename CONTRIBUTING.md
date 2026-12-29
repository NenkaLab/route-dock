# Contributing to RouteDock

Fixes, translations and reports from macOS and Linux are welcome. By taking part you agree to the [Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

- Report security problems privately: [SECURITY.md](SECURITY.md).
- For a bug or an idea, check the [open issues](https://github.com/NenkaLab/route-dock/issues) first.
- For a larger change, open an issue before the pull request.

## Set up and test

[docs/Build.md](docs/Build.md) explains how to run RouteDock from source and run the tests. CI runs the same tests on Windows, Linux and macOS.

Try your change in the app too, on a real machine if it touches TUN, the firewall, the system proxy or the Direct line. [TESTING.md](TESTING.md) (Korean) lists what to check.

## Pull requests

- Keep one change per pull request.
- Say what you checked and on which system.
- AI tools are fine. Check the result yourself before sending it.
- Start commit messages with the area and describe the change in plain words, such as `Editor: keep the port when the type changes`.
- Update the README, [FUNCTIONS.md](FUNCTIONS.md) and `locales/help/` when something people see changes.
- A new dependency needs a license compatible with GPL-3.0, added to `licenses/`.

## Translations

The app's text is in `locales/<language>.json` and its guide in `locales/help/`. Add new text to every language. If you cannot translate it, leave it in English and say so in the pull request.

## License

Contributions are released under [GPL-3.0](LICENSE).
