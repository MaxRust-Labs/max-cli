[MaxRust Labs](https://github.com/MaxRust-Labs) · [English](README.md) · [Русский](README.ru.md)

# MaxCLI

[План 0.2.0](https://github.com/MaxRust-Labs/max-cli/blob/main/ROADMAP.ru.md) · [Milestone](https://github.com/MaxRust-Labs/max-cli/milestone/1) · [Все планы](https://github.com/MaxRust-Labs/.github/blob/main/ROADMAP.ru.md)

Терминальный клиент MAX на Ratatui. Установите стабильную версию Rust и запустите команды из корня этого репозитория.

~~~sh
cargo test --locked
cargo run --locked -- --help
cargo run --locked -- tui
~~~

Для первого входа откройте `cargo run --locked -- auth --help`. Храните файл сессии в секрете. При переходе из MaxRust укажите существующий файл через `--session-file <ПУТЬ>` перед подкомандой.

[Команды и горячие клавиши](USAGE.ru.md) · [MaxRust](https://github.com/MaxRust-Labs/max-rust)
