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

## Локальные настройки

Глобальные флаги указывайте перед подкомандой. Для первого запуска со своим путём создайте каталог и выполните `cargo run --locked -- --session-file ./data/max.session.json auth`. По умолчанию JSON-сессия хранится в `./max.session.json` относительно рабочего каталога. С `--sqlite ./data/max.db` клиент использует SQLite вместо JSON-файла; для следующих команд указывайте тот же флаг. Если сессия не читается, проверьте, что путь ведёт к доступному для чтения файлу, прежде чем повторять вход.

[Команды и горячие клавиши](USAGE.ru.md) · [MaxRust](https://github.com/MaxRust-Labs/max-rust)
