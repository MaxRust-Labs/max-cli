[English](ROADMAP.md) · [Русский](ROADMAP.ru.md) · [All roadmaps](https://github.com/MaxRust-Labs/.github/blob/main/ROADMAP.md) · [Milestone 0.2.0](https://github.com/MaxRust-Labs/max-cli/milestone/1)

# max-cli · 0.2.0

Release MaxCLI with a pinned MaxRust 0.2.x.

Each row links to its GitHub issue. Versions are targets, not published tags.

| Version | Work | Acceptance criteria |
|---|---|---|
| [0.1.0](https://github.com/MaxRust-Labs/max-cli/issues/1) | Extract the Ratatui client with its Git history and pin max-client | A fresh clone builds without a sibling workspace and displays help |
| [0.1.1](https://github.com/MaxRust-Labs/max-cli/issues/2) | Document flags, data paths and settings | Test first launch, a custom directory and an unreadable config |
| [0.1.2](https://github.com/MaxRust-Labs/max-cli/issues/3) | Improve navigation and keyboard help | Resizing preserves the selected chat and input focus |
| [0.1.3](https://github.com/MaxRust-Labs/max-cli/issues/4) | Display network state and session errors | Test restart, disconnect and session expiry |
| [0.1.4](https://github.com/MaxRust-Labs/max-cli/issues/5) | Use the updated SDK for messaging and attachments | Check history, sending, an attachment and an incoming event without duplicates |
| [0.1.5](https://github.com/MaxRust-Labs/max-cli/issues/6) | Automate Windows, Linux and macOS builds | Extracted binaries print version and help on each platform |
| [0.1.6](https://github.com/MaxRust-Labs/max-cli/issues/7) | Test against the proposed MaxRust 0.2.0 revision and update instructions | Follow the README to install and launch on a clean system |
| [0.2.0](https://github.com/MaxRust-Labs/max-cli/issues/8) | Release MaxCLI with a pinned MaxRust 0.2.x | Publish tested archives and checksums for all three platforms |

Related work · [max-rust#1](https://github.com/MaxRust-Labs/max-rust/issues/1)

## When MAX changes

Plan daily checks of public Mobile and Web versions and offline tests via [MAX Watch](https://github.com/MaxRust-Labs/.github/issues/3). Server changes can be silent. Verify live behavior manually before releases and after incident reports. Keep account data out of CI.

Add a regression test for each confirmed break. A critical fix takes the next free patch number on the affected project. Shift planned numbers in both roadmaps and issues, and port the fix to main. Never reuse tags.
