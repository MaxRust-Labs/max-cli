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
| `--preserve-deleted` | `false` | Сохранять удалённые удалённо сообщения с меткой `[Удалено удалённо]` |
| `--resource-profile <PROFILE>` | `standard` | Профиль кэша: `compact` \| `standard` \| `desktop` |
| `--timeout-secs <SEC>` | `20` | Таймаут RPC-запросов |
| `--device-id <ID>` | — | Переопределить `deviceId` в `SESSION_INIT (6)` |
| `--apk <PATH>` | — | Считать хэши аттестации динамически из `.apk` |
| `--proxy <URL>` | — | Прокси (`socks5://...` или `http://...`) |
| `--fallback <HOST:PORT>` | — | Запасной эндпоинт (можно указать несколько раз) |

### Все подкоманды `max-cli` (совместимо с MaxRust `67e285a` / `0.30.0`)

| Категория | Команды и примеры |
| :--- | :--- |
| **Сессия и аккаунт** | `probe` · `auth --phone +79990001122 [--resend]` · `login` · `logout` · `sessions` · `sessions-terminate` · `qr-approve --link "..."` · `profile-update [--first-name ...] [--last-name ...] [--description ...]` · `two-fa [--set-password ... \| --update-password ... \| --remove] [--hint ...]` |
| **TUI-мессенджер** | `tui` (алиас `chat`) `[--mouse] [--log-file app.log] [--no-typing]` |
| **Чаты** | `chats [--all]` · `chat-info --chat ID` · `chat-search --query "слово" [--public]` · `chat-members --chat ID [--query Q]` · `chat-join --link "..."` · `chat-leave --chat ID` · `chat-hide --chat ID` · `chat-rename --chat ID --title "..."` · `chat-clear --chat ID [--for-all]` · `chat-delete --chat ID [--for-all]` · `chat-check-link --link "..." [--kind chat\|channel\|user]` · `chat-common --users 1,2` · `chat-media --chat ID [--types PHOTO,VIDEO]` · `chat-suggest [--chat ID] [--folder ID]` · `chat-bot --chat ID [--bot-id ID]` |
| **Закрепы и комментарии** | `pinned --chat ID [--limit 20]` · `chat-pin --chat ID (--msg ID [--unpin] \| --unpin-all) [--for-me] [--silent]` · `comments --chat ID --posts 1,2` |
| **Сообщения** | `history --chat 0 --limit 20` · `send --chat 0 --text "hi" [--reply-to ID] [--silent] [--schedule MS] [--no-notify-sender]` · `edit --chat 0 --msg ID --text "..."` · `delete --chat 0 --ids 1,2 [--for-me]` · `forward --from-chat A --msg ID --to-chat B [--text "..."]` · `mark-read --chat 0 [--msg ID] [--time MS]` · `search --chat 0 --query "слово"` · `react --chat 0 --msg ID --emoji "👍" [--cancel]` · `msg-get --chat 0 --ids 1,2,3` · `msg-stats --chat 0 --ids 1,2` · `share-preview --text "..."` · `delete-range --chat ID --start-ms T1 --end-ms T2` · `location-stop --chat ID --msg ID` |
| **SQLite локальный кэш** | `fts --query "слово" [--chat ID] [--limit 20]` · `outbox --chat ID` · `outbox-retry --chat ID --cid CID` |
| **Медиа и речь** | `send-media --chat 0 --kind <photo\|file\|voice\|circle> --path FILE [--caption "..."] [--encode]` · `transcribe --chat 0 --msg MSG_ID --media MEDIA_ID` |
| **Контакты и папки** | `contacts [--resolve]` · `contact-action --action <add\|remove\|block\|unblock> --id ID` · `blocked-list` · `whois --phone +79990001122` · `send-contact --chat 0 (--contact-id ID \| --phone +7...) [--vcf file.vcf]` · `folders` · `folder-update --id ID --title "Работа" [--include 1,2] [--exclude 3] [--filters UNREAD,CHANNELS] [--options ...] [--emoji "💼"]` · `folder-delete --ids ID1,ID2` |
| **Опросы, организации, трансляции** | `poll-vote --chat ID --poll PID --msg MID --answers 1,2` · `poll-voters --chat ID --poll PID --msg MID --answer AID` · `org-info (--ids 1,2 \| --chat ID)` · `livestream --chats 1,2` |
| **Ссылки-приглашения** | `links --chat CHAT_ID` · `link-create --chat CHAT_ID [--title "..."]` · `link-info --link "https://..."` |
| **Стикеры, истории, звонки, E2EE** | `stickers --query "привет" [--limit 10]` · `stories [--owner ID \| --id STORY_ID]` · `stories-manage [--history] [--stats-ids 1,2] [--story-id ID --owner UID --mark-viewed\|--react "🔥"]` · `calls [--chat ID]` · `calls-manage [--sync] [--clear-ids 1,2]` · `e2ee --chat 0 --peer-id ID --text "secret" [--send]` |

> Подсказка: `--chat 0` в CLI-командах означает «Избранное» (Saved Messages).

### Горячие клавиши `max-cli tui`

| Панель (фокус) | Клавиши | Действие |
| :--- | :--- | :--- |
| **Глобально** | `Tab` / `Shift+Tab` | Переключить активную панель (`Чаты` → `Ввод` → `Сообщения`) |
| | `Ctrl+F` / `Ctrl+L` | Поиск сообщений в чате / Догрузить все чаты (`CHATS_LIST 53`) |
| | `Ctrl+T` / `F5` / `F1` / `Ctrl+Q` | Индикация набора / Переподключение / Справка / Выйти |
| **Список чатов (`Chats`)** | `↑` `↓` / `[` `]` / `Enter` | Выбор чата / Папка чатов / Открыть чат |
| | `/` / `i` / `m` / `?` | Фильтр чатов / Инфо о чате / Прочитано / Справка |
| **Лента сообщений (`Messages`)** | `↑` `↓` / `PgUp` / `End` | Навигация / Подгрузить старую историю / В низ ленты |
| | `r` / `e` / `d` / `f` | Ответить / Редактировать / Удалить / Переслать |
| | `p` / `t` / `x` / `s` | Закрепить / Расшифровать / Повторить outbox / Поиск |
| | `l` / `L` (`a`) / `m` / `i` | `👍` / Выбор реакции (1–8, `c` — снять) / Прочитано / Инфо |
| **Поле ввода (`Input`)** | `Enter` / `Alt+Enter` | Отправить (или выполнить `/команду`) / Перенос строки |
| | `Ctrl+←/→` / `Ctrl+W` / `Ctrl+A/E/K` | Редактирование по словам и строкам |
| | `Ctrl+R` / `Ctrl+U` / `Esc` | Ответить / Подгрузить старую историю / Вернуться к чатам |

### Slash-команды в поле ввода TUI

`/help` · `/info` · `/read` · `/loadchats` · `/search <запрос>` · `/photo <путь> [подпись]` · `/file <путь> [подпись]` · `/voice <путь> [--encode]` · `/circle <путь> [--encode]` · `/forward <chat_id> <msg_id> [текст]` · `/pin` · `/unpin` · `/unpin-all` · `/transcribe` · `/stats` · `/stop-location` · `/retry` · `/typing [on|off]` · `/hide` · `/clear [--for-all]` · `/leave` · `/quit` (для отправки текста со слэшем используйте `//текст`).
