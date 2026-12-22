use clap::Subcommand;
use max_client::{MaxClient, SendMessageBuilder, SqliteStore};
use max_proto::payload::{
    ChatCheckLinkType, ChatMediaRequest, OrganizationId, PinnedAction, PinnedMessagesGetRequest,
    ProfileUpdateRequest,
};

use crate::state::chat_id_ref_for;
use crate::tui::ui::format_short_time;

/// Extended CLI subcommands covering full day-to-day usage and `max-rust` 0.9.0–0.30.0 APIs.
#[derive(Debug, Subcommand)]
pub enum ExtCommand {
    /// Edit an existing message (`MSG_EDIT 67`).
    Edit {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        msg: i64,
        #[arg(long)]
        text: String,
    },
    /// Delete messages by ID (`MSG_DELETE 66`).
    Delete {
        #[arg(long)]
        chat: i64,
        /// Comma-separated message IDs
        #[arg(long)]
        ids: String,
        /// Delete only for yourself
        #[arg(long, default_value_t = false)]
        for_me: bool,
    },
    /// Forward a message to another chat (`MSG_SEND 64`).
    Forward {
        #[arg(long)]
        from_chat: i64,
        #[arg(long)]
        msg: i64,
        #[arg(long)]
        to_chat: i64,
        #[arg(long)]
        text: Option<String>,
        #[arg(long, default_value_t = false)]
        silent: bool,
    },
    /// Explicitly mark a chat as read (`CHAT_MARK 50`).
    MarkRead {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        msg: Option<i64>,
        #[arg(long)]
        time: Option<i64>,
    },
    /// Fetch message view/forward statistics (`MSG_GET_STAT 74`).
    MsgStats {
        #[arg(long)]
        chat: i64,
        /// Comma-separated message IDs
        #[arg(long)]
        ids: String,
    },
    /// Request link preview attachments for text (`MSG_SHARE_PREVIEW 70`).
    SharePreview {
        #[arg(long)]
        text: String,
    },
    /// Fetch comment thread counters (`GET_COMMENTS_UPDATES 91`).
    Comments {
        #[arg(long)]
        chat: i64,
        /// Comma-separated post IDs
        #[arg(long)]
        posts: String,
    },
    /// Delete a message time range (`MSG_DELETE_RANGE 92`).
    DeleteRange {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        start_ms: i64,
        #[arg(long)]
        end_ms: i64,
        #[arg(long, default_value = "ALL")]
        item_type: String,
    },
    /// Explicitly stop an active live-location broadcast (`LOCATION_STOP 124`).
    LocationStop {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        msg: i64,
    },
    /// Search local SQLite history with FTS5 (requires --sqlite).
    Fts {
        #[arg(long)]
        query: String,
        #[arg(long)]
        chat: Option<i64>,
        #[arg(long, default_value_t = 20)]
        limit: i64,
    },
    /// Inspect SQLite outbox entries for a chat (requires --sqlite).
    Outbox {
        #[arg(long)]
        chat: i64,
    },
    /// Re-queue a failed/pending SQLite outbox message by CID (requires --sqlite).
    OutboxRetry {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        cid: i64,
    },
    /// Show detailed chat info, pin count, organization link, and livestream metadata.
    ChatInfo {
        #[arg(long)]
        chat: i64,
    },
    /// Search chats locally/server-side or globally (`CHAT_SEARCH` / `PUBLIC_SEARCH`).
    ChatSearch {
        #[arg(long)]
        query: String,
        #[arg(long, default_value_t = false)]
        public: bool,
        #[arg(long, default_value_t = 20)]
        limit: i32,
    },
    /// List chat members (`CHAT_MEMBERS 59`).
    ChatMembers {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        limit: Option<i32>,
        #[arg(long)]
        marker: Option<i64>,
    },
    /// Join a chat or channel by invite link (`CHAT_JOIN 57`).
    ChatJoin {
        #[arg(long)]
        link: String,
    },
    /// Leave a chat or channel (`CHAT_LEAVE 58`).
    ChatLeave {
        #[arg(long)]
        chat: i64,
    },
    /// Hide a chat without deleting history (`CHAT_HIDE 196`).
    ChatHide {
        #[arg(long)]
        chat: i64,
    },
    /// Rename a chat (`CHAT_UPDATE 55`).
    ChatRename {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        title: String,
    },
    /// Clear chat message history (`CHAT_CLEAR 52`).
    ChatClear {
        #[arg(long)]
        chat: i64,
        #[arg(long, default_value_t = false)]
        for_all: bool,
    },
    /// Delete a chat (`CHAT_DELETE 54`).
    ChatDelete {
        #[arg(long)]
        chat: i64,
        #[arg(long, default_value_t = false)]
        for_all: bool,
    },
    /// Validate a chat, channel, or user link without joining (`CHAT_CHECK_LINK 56`).
    ChatCheckLink {
        #[arg(long)]
        link: String,
        /// Link kind: chat | channel | user
        #[arg(long, default_value = "chat")]
        kind: String,
    },
    /// List common chats shared with specific user IDs (`CHAT_SEARCH_COMMON_PARTICIPANTS 198`).
    ChatCommon {
        /// Comma-separated user IDs
        #[arg(long)]
        users: String,
        #[arg(long)]
        limit: Option<i32>,
        #[arg(long, default_value_t = 10)]
        max_pages: usize,
    },
    /// Browse chat media gallery (`CHAT_MEDIA 51`).
    ChatMedia {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        from_msg: Option<i64>,
        /// Comma-separated attach types (e.g. PHOTO,VIDEO,FILE,AUDIO)
        #[arg(long, default_value = "PHOTO,VIDEO")]
        types: String,
        #[arg(long, default_value_t = 20)]
        limit: i32,
    },
    /// Show recommended chats (`CHAT_SUGGEST 300`).
    ChatSuggest {
        #[arg(long)]
        chat: Option<i64>,
        #[arg(long)]
        folder: Option<String>,
    },
    /// Inspect bot commands menu (`144`) or bot info (`145`).
    ChatBot {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        bot_id: Option<i64>,
    },
    /// List pinned messages in a chat (`240` / `241`).
    Pinned {
        #[arg(long)]
        chat: i64,
        #[arg(long, default_value_t = 20)]
        limit: i32,
    },
    /// Pin, unpin, or unpin all messages in a chat (`PINNED_MESSAGE_UPDATE 242`).
    ChatPin {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        msg: Option<i64>,
        #[arg(long, default_value_t = false)]
        unpin: bool,
        #[arg(long, default_value_t = false)]
        unpin_all: bool,
        #[arg(long, default_value_t = false)]
        for_me: bool,
        #[arg(long, default_value_t = false)]
        silent: bool,
    },
    /// List cached contacts (optionally resolving missing IDs).
    Contacts {
        #[arg(long, default_value_t = false)]
        resolve: bool,
    },
    /// Add, remove, block, or unblock a contact (`CONTACT_UPDATE`).
    ContactAction {
        /// Action: add | remove | block | unblock
        #[arg(long)]
        action: String,
        #[arg(long)]
        id: i64,
        #[arg(long)]
        first_name: Option<String>,
        #[arg(long)]
        last_name: Option<String>,
    },
    /// List blocked contacts (`CONTACT_LIST`).
    BlockedList {
        #[arg(long)]
        from: Option<i32>,
        #[arg(long, default_value_t = 50)]
        limit: i32,
    },
    /// Vote in a poll (`SEND_VOTE`).
    PollVote {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        poll: i64,
        #[arg(long)]
        msg: i64,
        /// Comma-separated answer IDs
        #[arg(long)]
        answers: String,
    },
    /// List voters for a poll answer option (`VOTERS_LIST_BY_ANSWER 305`).
    PollVoters {
        #[arg(long)]
        chat: i64,
        #[arg(long)]
        poll: i64,
        #[arg(long)]
        msg: i64,
        #[arg(long)]
        answer: i32,
        #[arg(long)]
        marker: Option<i64>,
    },
    /// Fetch organization cards (`ORG_INFO 256`) or organization linked to a chat (`ENTITY_ORG_INFO 308`).
    OrgInfo {
        /// Comma-separated organization IDs for ORG_INFO (256)
        #[arg(long)]
        ids: Option<String>,
        /// Chat ID for ENTITY_ORG_INFO (308)
        #[arg(long)]
        chat: Option<i64>,
    },
    /// Fetch livestream metadata (`CHAT_LIVESTREAM_INFO 62`).
    Livestream {
        /// Comma-separated chat IDs
        #[arg(long)]
        chats: String,
    },
    /// Approve a QR login link for Desktop/Web (`AUTH_QR_APPROVE`).
    QrApprove {
        #[arg(long)]
        link: String,
    },
    /// Log out on the server (`LOGOUT 20`).
    Logout,
    /// Update account profile fields (`PROFILE 16`).
    ProfileUpdate {
        #[arg(long)]
        first_name: Option<String>,
        #[arg(long)]
        last_name: Option<String>,
        #[arg(long)]
        description: Option<String>,
    },
    /// Sync call history cursor (`CALL_HISTORY 163`) or clear records (`CALL_HISTORY_CLEAR 164`).
    CallsManage {
        /// Sync call history using CALL_HISTORY (163)
        #[arg(long, default_value_t = false)]
        sync: bool,
        #[arg(long, default_value_t = 0)]
        sync_cursor: i64,
        /// Comma-separated call history IDs to clear (164)
        #[arg(long)]
        clear_ids: Option<String>,
    },
    /// Read stories history (`219`), stats (`211`), mark viewed, or react.
    StoriesManage {
        #[arg(long, default_value_t = false)]
        history: bool,
        /// Comma-separated story IDs for STORIES_GET_STATS (211)
        #[arg(long)]
        stats_ids: Option<String>,
        #[arg(long)]
        story_id: Option<i64>,
        #[arg(long)]
        owner: Option<i64>,
        #[arg(long)]
        react: Option<String>,
        #[arg(long, default_value_t = false)]
        mark_viewed: bool,
        #[arg(long, default_value_t = 30)]
        limit: i32,
    },
}

fn parse_i64_csv(raw: &str) -> Result<Vec<i64>, Box<dyn std::error::Error>> {
    let ids = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::parse::<i64>)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ids)
}

pub async fn run_offline_sqlite(
    cmd: &ExtCommand,
    sqlite_path: Option<&std::path::Path>,
) -> Result<Option<()>, Box<dyn std::error::Error>> {
    match cmd {
        ExtCommand::Fts { query, chat, limit } => {
            let path = sqlite_path.ok_or("fts requires --sqlite <PATH>")?;
            let store = SqliteStore::open(path).await?;
            let hits = store.search_messages_fts(query, *chat, (*limit).max(1)).await?;
            println!("Локальный поиск FTS «{query}» (найдено: {}):", hits.len());
            for hit in &hits {
                let ts = format_short_time(hit.time);
                let deleted = if hit.deleted_remotely_at.is_some() {
                    " [удалено]"
                } else {
                    ""
                };
                println!(
                    "  [{ts}] chat={} #{} sender={}{deleted}: {}",
                    hit.chat_id, hit.message_id, hit.sender, hit.snippet
                );
            }
            Ok(Some(()))
        }
        ExtCommand::Outbox { chat } => {
            let path = sqlite_path.ok_or("outbox requires --sqlite <PATH>")?;
            let store = SqliteStore::open(path).await?;
            let items = store.list_outbox_for_chat(*chat).await?;
            println!("Outbox для чата {chat} ({}):", items.len());
            for item in &items {
                println!(
                    "  cid={} status={:?} attempts={} err={:?}",
                    item.cid, item.status, item.attempts, item.last_error
                );
            }
            Ok(Some(()))
        }
        _ => Ok(None),
    }
}

pub async fn run_ext_command(
    cmd: &ExtCommand,
    client: &MaxClient,
    now_ms: i64,
) -> Result<(), Box<dyn std::error::Error>> {
    match cmd {
        ExtCommand::Edit { chat, msg, text } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let resp = client.messages().edit(chat_id, *msg, text.clone()).await?;
            println!(
                "Отредактировано: chat_id={}, msg_id={}",
                chat_id,
                resp.message.map(|m| m.id).unwrap_or(*msg)
            );
        }
        ExtCommand::Delete { chat, ids, for_me } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let msg_ids = parse_i64_csv(ids)?;
            let resp = client.messages().delete(chat_id, msg_ids, *for_me).await?;
            println!(
                "Удалено сообщений: {} (chat_id={})",
                resp.message_ids.len(),
                resp.chat_id
            );
        }
        ExtCommand::Forward {
            from_chat,
            msg,
            to_chat,
            text,
            silent,
        } => {
            let (src, dst) = {
                let cache = client.cache().read().unwrap();
                (cache.resolve_chat_id(*from_chat), cache.resolve_chat_id(*to_chat))
            };
            let mut builder = SendMessageBuilder::new(dst)
                .forward(src, *msg)
                .silent(*silent);
            if let Some(t) = text {
                builder = builder.text(t.clone());
            }
            let resp = client.messages().send(builder).await?;
            println!(
                "Переслано: chat_id={}, message_id={}",
                resp.chat_id,
                resp.message.map(|m| m.id).unwrap_or(0)
            );
        }
        ExtCommand::MarkRead { chat, msg, time } => {
            let (chat_id, default_time, default_msg) = {
                let cache = client.cache().read().unwrap();
                let resolved = cache.resolve_chat_id(*chat);
                match cache.latest_confirmed_message(resolved) {
                    Some(m) => (resolved, m.time, (m.id != 0).then_some(m.id)),
                    None => (resolved, now_ms, None),
                }
            };
            let resp = client
                .messages()
                .mark_read(
                    chat_id,
                    time.unwrap_or(default_time),
                    msg.or(default_msg),
                )
                .await?;
            println!(
                "Прочитано: chat_id={}, mark={}, unread={}",
                chat_id, resp.mark, resp.unread
            );
        }
        ExtCommand::MsgStats { chat, ids } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let msg_ids = parse_i64_csv(ids)?;
            let resp = client.messages().get_stats(chat_id, msg_ids).await?;
            println!("Статистика сообщений (chat_id={chat_id}):");
            for (id, entry) in &resp.stats {
                match entry {
                    Some(c) => println!("  #{id}: views={}, forwards={}", c.views, c.forwards),
                    None => println!("  #{id}: (нет данных)"),
                }
            }
        }
        ExtCommand::SharePreview { text } => {
            let resp = client.messages().share_preview(text.clone()).await?;
            println!("Вложений превью: {}", resp.attachments.len());
            for a in &resp.attachments {
                println!("  {} title={:?} url={:?}", a.attach_type, a.title, a.url);
            }
        }
        ExtCommand::Comments { chat, posts } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let post_ids = parse_i64_csv(posts)?;
            let resp = client.chats().get_comments_updates(chat_id, post_ids).await?;
            for item in &resp.comments_info_updates {
                let total = item
                    .comments_info
                    .as_ref()
                    .map(|i| i.total_count)
                    .unwrap_or(0);
                println!("  post_id={}: комментариев={total}", item.post_id);
            }
        }
        ExtCommand::DeleteRange {
            chat,
            start_ms,
            end_ms,
            item_type,
        } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let resp = client
                .messages()
                .delete_range(chat_id, *start_ms, *end_ms, item_type.clone())
                .await?;
            println!(
                "Диапазон удалён (chat_id={chat_id}, start={start_ms}, end={end_ms}, chat_updated={})",
                resp.chat.is_some()
            );
        }
        ExtCommand::LocationStop { chat, msg } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            client.messages().stop_location(chat_id, *msg).await?;
            println!("Трансляция геолокации остановлена (chat_id={chat_id}, message_id={msg})");
        }
        ExtCommand::OutboxRetry { chat, cid } => {
            let requeued = client.messages().retry_outbox(*chat, *cid).await?;
            if requeued {
                println!("Повторная отправка поставлена в очередь (chat={chat}, cid={cid})");
            } else {
                println!("Элемент outbox не найден (используйте --sqlite)");
            }
        }
        ExtCommand::ChatInfo { chat } => {
            let (chat_id, chat_ref) = {
                let cache = client.cache().read().unwrap();
                let resolved = cache.resolve_chat_id(*chat);
                (resolved, chat_id_ref_for(&cache, resolved))
            };
            let info = client.chats().info(vec![chat_id]).await?;
            if let Some(c) = info.chats.first() {
                println!(
                    "Чат #{}: title={:?} type={} participants={} unread={} last_mention={}",
                    c.id, c.title, c.chat_type, c.participants_count, c.new_messages, c.last_mention_message_id
                );
                if let Some(desc) = &c.description {
                    println!("  Описание: {desc}");
                }
                if let Some(pin) = &c.pinned_message {
                    println!("  Закреп: #{} {}", pin.id, pin.preview());
                }
            } else {
                println!("Чат {chat_id} не найден в ответе CHAT_INFO");
            }
            if let Ok(pins) = client.chats().get_pinned_states(vec![chat_ref]).await {
                if let Some(st) = pins.pinned_messages_states.first() {
                    if let Some(count) = st.total_pinned_messages_count {
                        println!("  Закреплено (state): {count}");
                    }
                }
            }
            if let Ok(org) = client.chats().entity_org_info(chat_id).await {
                if let Some(o) = org.organization {
                    println!("  Организация: {} (id={})", o.name.unwrap_or_default(), o.id);
                }
            }
            if let Ok(ls) = client.chats().livestream_info(vec![chat_id]).await {
                if !ls.live_streams.is_empty() {
                    println!("  Трансляции: {} шт.", ls.live_streams.len());
                }
            }
        }
        ExtCommand::ChatSearch {
            query,
            public,
            limit,
        } => {
            if *public {
                let resp = client.chats().search_public(query.clone(), *limit, None).await?;
                println!("Глобальный поиск «{query}»: {resp:#?}");
            } else {
                let resp = client.chats().search(query.clone(), *limit, None).await?;
                println!("Поиск чатов «{query}»: {resp:#?}");
            }
        }
        ExtCommand::ChatMembers {
            chat,
            query,
            limit,
            marker,
        } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let resp = client
                .chats()
                .members(chat_id, None, *marker, *limit, query.clone())
                .await?;
            println!(
                "Участники чата {chat_id}: {} шт. (marker={:?})",
                resp.members.len(),
                resp.marker
            );
            for m in &resp.members {
                println!("  user_id={} ({})", m.contact.id, m.contact.display_name());
            }
        }
        ExtCommand::ChatJoin { link } => {
            let resp = client.chats().join_by_link(link.clone()).await?;
            println!(
                "Вступили в чат: {:?}",
                resp.chat.map(|c| (c.id, c.title))
            );
        }
        ExtCommand::ChatLeave { chat } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            client.chats().leave(chat_id).await?;
            println!("Покинули чат {chat_id}");
        }
        ExtCommand::ChatHide { chat } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            client.chats().hide(chat_id).await?;
            println!("Чат {chat_id} скрыт");
        }
        ExtCommand::ChatRename { chat, title } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            client.chats().set_title(chat_id, title.clone()).await?;
            println!("Чат {chat_id} переименован в «{title}»");
        }
        ExtCommand::ChatClear { chat, for_all } => {
            let (chat_id, last_time) = {
                let cache = client.cache().read().unwrap();
                let id = cache.resolve_chat_id(*chat);
                let ts = cache
                    .chats
                    .get(&id)
                    .map(|c| c.last_event_time)
                    .unwrap_or(now_ms);
                (id, ts)
            };
            client.chats().clear(chat_id, last_time, *for_all).await?;
            println!("История чата {chat_id} очищена (for_all={for_all})");
        }
        ExtCommand::ChatDelete { chat, for_all } => {
            let (chat_id, last_time) = {
                let cache = client.cache().read().unwrap();
                let id = cache.resolve_chat_id(*chat);
                let ts = cache
                    .chats
                    .get(&id)
                    .map(|c| c.last_event_time)
                    .unwrap_or(now_ms);
                (id, ts)
            };
            client.chats().delete(chat_id, last_time, *for_all).await?;
            println!("Чат {chat_id} удалён (for_all={for_all})");
        }
        ExtCommand::ChatCheckLink { link, kind } => {
            let link_type = match kind.to_ascii_lowercase().as_str() {
                "channel" => ChatCheckLinkType::Channel,
                "user" => ChatCheckLinkType::User,
                _ => ChatCheckLinkType::Chat,
            };
            client.chats().check_link(link.clone(), link_type).await?;
            println!("Ссылка допустима: {link} ({kind})");
        }
        ExtCommand::ChatCommon {
            users,
            limit,
            max_pages,
        } => {
            let user_ids = parse_i64_csv(users)?;
            let res = client
                .chats()
                .common_chats_all(user_ids, *limit, (*max_pages).max(1))
                .await?;
            println!(
                "Общие чаты: {} (has_more={}, stopped={:?})",
                res.chats.len(),
                res.has_more,
                res.stopped_reason
            );
            for c in &res.chats {
                println!("  #{} [{}] {}", c.id, c.chat_type, c.title.as_deref().unwrap_or(""));
            }
        }
        ExtCommand::ChatMedia {
            chat,
            from_msg,
            types,
            limit,
        } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let attach_types: Vec<String> = types
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_ascii_uppercase())
                .collect();
            let resp = client
                .chats()
                .get_media(&ChatMediaRequest {
                    chat_id,
                    post_id: None,
                    message_id: *from_msg,
                    attach_types,
                    forward: Some(0),
                    backward: Some((*limit).max(1)),
                })
                .await?;
            println!(
                "Медиа чата {chat_id}: {} / total={} (pos={})",
                resp.messages.len(),
                resp.total,
                resp.pos
            );
            for m in &resp.messages {
                println!("  #{} [{}]: {}", m.id, format_short_time(m.time), m.preview());
            }
        }
        ExtCommand::ChatSuggest { chat, folder } => {
            let resp = client
                .chats()
                .suggest(*chat, folder.clone(), Vec::new())
                .await?;
            println!("Рекомендованных чатов: {}", resp.chats.len());
            for c in &resp.chats {
                println!("  #{} [{}] {}", c.id, c.chat_type, c.title.as_deref().unwrap_or(""));
            }
        }
        ExtCommand::ChatBot { chat, bot_id } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let cmds = client.chats().bot_commands(chat_id).await?;
            println!("Команды бота в чате {chat_id} ({}):", cmds.commands.len());
            for c in &cmds.commands {
                println!("  /{} — {}", c.name, c.description.as_deref().unwrap_or(""));
            }
            if let Some(bid) = bot_id {
                let info = client.chats().bot_info(*bid).await?;
                println!("Bot #{bid}: description={:?}", info.description);
            }
        }
        ExtCommand::Pinned { chat, limit } => {
            let (chat_id, chat_ref) = {
                let cache = client.cache().read().unwrap();
                let resolved = cache.resolve_chat_id(*chat);
                (resolved, chat_id_ref_for(&cache, resolved))
            };
            let states = client.chats().get_pinned_states(vec![chat_ref.clone()]).await?;
            let count = states
                .pinned_messages_states
                .first()
                .and_then(|s| s.total_pinned_messages_count)
                .unwrap_or(0);
            println!("Закреплённые сообщения чата {chat_id} (count={count}):");
            let list = client
                .chats()
                .get_pinned_messages(&PinnedMessagesGetRequest {
                    chat_id: chat_ref,
                    from: now_ms,
                    forward: None,
                    forward_time: None,
                    backward: Some((*limit).max(1)),
                    backward_time: None,
                })
                .await?;
            for m in &list.pinned_messages {
                println!("  #{} [{}]: {}", m.id, format_short_time(m.time), m.preview());
            }
        }
        ExtCommand::ChatPin {
            chat,
            msg,
            unpin,
            unpin_all,
            for_me,
            silent,
        } => {
            let (chat_id, chat_ref) = {
                let cache = client.cache().read().unwrap();
                let resolved = cache.resolve_chat_id(*chat);
                (resolved, chat_id_ref_for(&cache, resolved))
            };
            let (action, ids) = if *unpin_all {
                (PinnedAction::UnpinnedAll, Vec::new())
            } else {
                let mid = msg.ok_or("укажите --msg <ID> или --unpin-all")?;
                let act = if *unpin {
                    PinnedAction::Unpinned
                } else {
                    PinnedAction::Pinned
                };
                (act, vec![mid])
            };
            client
                .chats()
                .update_pinned_messages(chat_ref, action, ids, (*for_me).then_some(true), Some(!*silent))
                .await?;
            println!("Закреплённые сообщения обновлены (chat_id={chat_id}, action={action:?})");
        }
        ExtCommand::Contacts { resolve } => {
            if *resolve {
                let _ = client.contacts().resolve_missing_from_cache().await;
            }
            let cache = client.cache().read().unwrap();
            let mut list: Vec<_> = cache.contacts.values().collect();
            list.sort_by_key(|c| c.id);
            println!("Контактов в кэше: {}", list.len());
            for c in list {
                println!(
                    "  {:<12} {} (link={:?})",
                    c.id,
                    c.display_name(),
                    c.link
                );
            }
        }
        ExtCommand::ContactAction {
            action,
            id,
            first_name,
            last_name,
        } => match action.to_ascii_lowercase().as_str() {
            "add" => {
                client
                    .contacts()
                    .add(*id, first_name.clone(), last_name.clone())
                    .await?;
                println!("Контакт {id} добавлен");
            }
            "remove" => {
                client.contacts().remove(*id).await?;
                println!("Контакт {id} удалён");
            }
            "block" => {
                client.contacts().block(*id).await?;
                println!("Контакт {id} заблокирован");
            }
            "unblock" => {
                client.contacts().unblock(*id).await?;
                println!("Контакт {id} разблокирован");
            }
            other => {
                return Err(format!("неизвестное действие '{other}' (add|remove|block|unblock)").into());
            }
        },
        ExtCommand::BlockedList { from, limit } => {
            let resp = client.contacts().blocked_list(*from, *limit).await?;
            println!("Заблокировано: {} шт.", resp.contacts.len());
            for c in &resp.contacts {
                println!("  {} {}", c.id, c.display_name());
            }
        }
        ExtCommand::PollVote {
            chat,
            poll,
            msg,
            answers,
        } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let answer_ids = parse_i64_csv(answers)?;
            client
                .polls()
                .vote(chat_id, *poll, *msg, answer_ids)
                .await?;
            println!("Голос отправлен (poll_id={poll}, msg_id={msg})");
        }
        ExtCommand::PollVoters {
            chat,
            poll,
            msg,
            answer,
            marker,
        } => {
            let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat);
            let resp = client
                .polls()
                .voters_by_answer(chat_id, *poll, *msg, *answer, *marker)
                .await?;
            println!(
                "Проголосовавшие (answer={answer}): {} шт. (marker={})",
                resp.voters.len(),
                resp.marker
            );
            for v in &resp.voters {
                println!("  {v:?}");
            }
        }
        ExtCommand::OrgInfo { ids, chat } => {
            if let Some(chat_raw) = chat {
                let chat_id = client.cache().read().unwrap().resolve_chat_id(*chat_raw);
                let resp = client.chats().entity_org_info(chat_id).await?;
                match resp.organization {
                    Some(org) => println!(
                        "Организация чата {chat_id}: {} (id={})",
                        org.name.unwrap_or_default(),
                        org.id
                    ),
                    None => println!("Чат {chat_id} не привязан к организации"),
                }
            } else if let Some(raw_ids) = ids {
                let org_ids = parse_i64_csv(raw_ids)?
                    .into_iter()
                    .map(OrganizationId)
                    .collect();
                let resp = client.chats().org_info(org_ids).await?;
                println!("Организаций: {}", resp.organizations.len());
                for o in &resp.organizations {
                    println!("  id={} name={:?}", o.id, o.name);
                }
            } else {
                return Err("укажите --ids <ID1,ID2> или --chat <CHAT_ID>".into());
            }
        }
        ExtCommand::Livestream { chats } => {
            let chat_ids = parse_i64_csv(chats)?;
            let resp = client.chats().livestream_info(chat_ids).await?;
            println!("Трансляции ({}):", resp.live_streams.len());
            for ls in &resp.live_streams {
                println!("  chat_id={} update_time={}", ls.chat_id, ls.update_time);
            }
        }
        ExtCommand::QrApprove { link } => {
            client.sessions().approve_qr(link.clone()).await?;
            println!("QR-вход подтверждён");
        }
        ExtCommand::Logout => {
            client.sessions().logout().await?;
            println!("Выполнен выход из текущей сессии (LOGOUT 20)");
        }
        ExtCommand::ProfileUpdate {
            first_name,
            last_name,
            description,
        } => {
            let req = ProfileUpdateRequest {
                first_name: first_name.clone(),
                last_name: last_name.clone(),
                description: description.clone(),
                link: None,
                photo_token: None,
                photo_id: None,
            };
            let resp = client.sessions().update_profile(req).await?;
            let name = resp
                .profile
                .map(|p| p.contact.display_name())
                .unwrap_or_default();
            println!("Профиль обновлён: {name}");
        }
        ExtCommand::CallsManage {
            sync,
            sync_cursor,
            clear_ids,
        } => {
            if *sync {
                let resp = client.calls().sync_history(*sync_cursor).await?;
                println!(
                    "Синхронизировано звонков: {} (callHistorySync={})",
                    resp.calls.len(),
                    resp.call_history_sync
                );
            }
            if let Some(raw) = clear_ids {
                let ids = parse_i64_csv(raw)?;
                client.calls().clear_history(ids).await?;
                println!("Записи истории звонков удалены");
            }
            if !*sync && clear_ids.is_none() {
                return Err("укажите --sync или --clear-ids <ID1,ID2>".into());
            }
        }
        ExtCommand::StoriesManage {
            history,
            stats_ids,
            story_id,
            owner,
            react,
            mark_viewed,
            limit,
        } => {
            if *history {
                let resp = client.stories().history(*limit, None).await?;
                println!("История публикаций историй: {} шт.", resp.stories.len());
                for s in &resp.stories {
                    println!("  #{} created={} text={:?}", s.id, s.created_at, s.text);
                }
            }
            if let Some(raw) = stats_ids {
                let ids = parse_i64_csv(raw)?;
                let resp = client.stories().get_stats(ids).await?;
                println!("Статистика историй: {:?}", resp.stats);
            }
            if *mark_viewed {
                let (sid, oid) = (
                    story_id.ok_or("укажите --story-id")?,
                    owner.ok_or("укажите --owner")?,
                );
                client.stories().mark_viewed(sid, oid).await?;
                println!("История #{sid} отмечена просмотренной");
            }
            if let Some(emoji) = react {
                let (sid, oid) = (
                    story_id.ok_or("укажите --story-id")?,
                    owner.ok_or("укажите --owner")?,
                );
                client.stories().react(sid, oid, emoji.clone()).await?;
                println!("Реакция {emoji} отправлена на историю #{sid}");
            }
        }
        ExtCommand::Fts { .. } | ExtCommand::Outbox { .. } => unreachable!(),
    }
    Ok(())
}
