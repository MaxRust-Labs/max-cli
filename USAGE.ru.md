# Шпаргалка по `max-cli` и горячим клавишам TUI

### Общие флаги `max-cli`

```bash
cargo run --locked -- [GLOBAL_FLAGS] <SUBCOMMAND>
```

| Флаг | По умолчанию | Описание |
| :--- | :--- | :--- |
| `--host <HOST>` | `api2.oneme.ru` | Целевой сервер |
| `--port <PORT>` | `443` | Порт сервера |
| `--session-file <PATH>` | `max.session.json` | JSON-файл сессии и чекпоинта |
| `--sqlite <PATH>` | — | Использовать SQLite (`SqliteStore`) вместо JSON |
| `--apk <PATH>` | — | Считать хэши аттестации динамически из `.apk` |
| `--proxy <URL>` | — | Прокси (`socks5://...` или `http://...`) |
| `--fallback <HOST:PORT>` | — | Запасной эндпоинт (можно указать несколько раз) |

### Все подкоманды `max-cli`

| Категория | Команды и примеры |
| :--- | :--- |
| **Сессия и вход** | `probe` · `auth --phone +79990001122 [--resend]` · `login` · `sessions` · `sessions-terminate` · `two-fa [--set-password ... \| --update-password ... \| --remove] [--hint ...]` |
| **TUI-мессенджер** | `tui` (алиас `chat`) `[--mouse] [--log-file app.log] [--no-typing]` |
| **Чаты и сообщения** | `chats` · `history --chat 0 --limit 20` · `send --chat 0 --text "hi" [--reply-to ID] [--silent] [--schedule MS] [--no-notify-sender]` · `send-contact --chat 0 (--contact-id ID \| --phone +7...) [--vcf file.vcf]` · `search --chat 0 --query "слово"` · `react --chat 0 --msg ID --emoji "👍" [--cancel]` · `msg-get --chat 0 --ids 1,2,3` |
| **Медиа и речь** | `send-media --chat 0 --kind <photo\|file\|voice\|circle> --path FILE [--caption "..."] [--encode]` · `transcribe --chat 0 --msg MSG_ID --media MEDIA_ID` |
| **Контакты и папки** | `whois --phone +79990001122` · `folders` · `folder-update --id ID --title "Работа" [--include 1,2] [--exclude 3] [--filters UNREAD,CHANNELS] [--options ...] [--emoji "💼"]` · `folder-delete --ids ID1,ID2` |
| **Ссылки-приглашения** | `links --chat CHAT_ID` · `link-create --chat CHAT_ID [--title "..."]` · `link-info --link "https://..."` |
| **Стикеры, истории, звонки, E2EE** | `stickers --query "привет" [--limit 10]` · `stories [--owner ID \| --id STORY_ID]` · `calls [--chat ID]` · `e2ee --chat 0 --peer-id ID --text "secret" [--send]` |

> Подсказка: `--chat 0` в CLI-командах означает «Избранное» (Saved Messages).

### Горячие клавиши `max-cli tui`

| Панель (фокус) | Клавиши | Действие |
| :--- | :--- | :--- |
| **Глобально** | `Tab` / `Ctrl+Q` | Переключить активную панель (`Чаты` → `Сообщения` → `Ввод`) / Выйти |
| **Список чатов (`Chats`)** | `↑` `↓` / `Enter` | Выбор чата / Открыть чат |
| | `/` / `m` | Поиск по чатам / Пометить чат прочитанным |
| **Лента сообщений (`Messages`)** | `↑` `↓` / `PgUp` / `End` | Навигация по сообщениям / Подгрузить старую историю / В низ ленты |
| | `r` / `e` / `d` | Ответить / Редактировать / Удалить выбранное сообщение |
| | `l` / `m` | Поставить `👍` / Пометить прочитанным |
| **Поле ввода (`Input`)** | `Enter` / `Alt+Enter` | Отправить сообщение / Перенос строки |
| | `Ctrl+R` / `Ctrl+U` / `Esc` | Ответить на последнее / Подгрузить старую историю / Вернуться к чатам |
