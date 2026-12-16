[MaxRust Labs](https://github.com/MaxRust-Labs) · [English](README.md) · [Русский](README.ru.md)

# MaxCLI

[0.2.0 roadmap](https://github.com/MaxRust-Labs/max-cli/blob/main/ROADMAP.md) · [Milestone](https://github.com/MaxRust-Labs/max-cli/milestone/1) · [All roadmaps](https://github.com/MaxRust-Labs/.github/blob/main/ROADMAP.md)

A standalone Ratatui terminal client for the MAX mobile protocol. Install stable Rust and run these commands from this repository.

~~~sh
cargo test --locked
cargo run --locked -- --help
cargo run --locked -- tui
~~~

For a first login, see `cargo run --locked -- auth --help`. Keep your session file private. When migrating from the MaxRust workspace, pass the existing file with `--session-file <PATH>` before the subcommand.

[Команды и горячие клавиши](USAGE.ru.md) · [MaxRust](https://github.com/MaxRust-Labs/max-rust)
