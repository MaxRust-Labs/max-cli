pub mod commands;
pub mod input;
pub mod ui;

use std::io::{self, Stdout};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, Event, EventStream, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use futures_util::StreamExt;
use max_client::{ConnectionState, MaxClient, SendMessageBuilder, Update};
use max_core::{Clock, SystemClock};
use max_proto::payload::{Message, PinnedAction};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::sync::mpsc;

use crate::state::{
    chat_id_ref_for, filtered_chat_ids, ordered_folders, transcribable_media_id, AppState,
};
use crate::tui::commands::{parse_slash_command, ParseSlashResult, SlashCommand};
use crate::tui::input::TextInput;
use crate::tui::ui::UiLayout;

const HISTORY_PAGE_SIZE: i32 = 40;
const TYPING_THROTTLE: Duration = Duration::from_secs(4);
pub const QUICK_REACTIONS: &[&str] = &["👍", "❤️", "🔥", "😂", "😮", "😢", "👏", "🤔"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Chats,
    Input,
    Messages,
}

impl Focus {
    fn next(self) -> Self {
        match self {
            Self::Chats => Self::Input,
            Self::Input => Self::Messages,
            Self::Messages => Self::Chats,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::Chats => Self::Messages,
            Self::Input => Self::Chats,
            Self::Messages => Self::Input,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ComposerMode {
    Normal,
    Reply { message: Box<Message> },
    Edit { chat_id: i64, message_id: i64 },
    ConfirmDelete { chat_id: i64, message_id: i64 },
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    Help,
    ChatInfo {
        chat_id: i64,
        lines: Vec<String>,
    },
    SearchMessages {
        chat_id: i64,
        query: TextInput,
        results: Vec<Message>,
        selected: usize,
        loading: bool,
        editing_query: bool,
    },
    Reactions {
        chat_id: i64,
        message_id: i64,
        selected: usize,
    },
    Forward {
        from_chat_id: i64,
        message_id: i64,
        filter: TextInput,
        selected: usize,
    },
    ConfirmLeave {
        chat_id: i64,
        title: String,
    },
    ConfirmClear {
        chat_id: i64,
        title: String,
        for_all: bool,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct TuiOptions {
    pub mouse: bool,
    pub send_typing: bool,
}

enum UiFeedback {
    Notice(String),
    HistoryFinished,
    DataUpdated,
    SearchResults {
        chat_id: i64,
        query: String,
        results: Vec<Message>,
    },
    ChatInfoReady {
        chat_id: i64,
        extra_lines: Vec<String>,
    },
    RestoreEditText {
        chat_id: i64,
        message_id: i64,
        text: String,
    },
}

pub struct TuiApp {
    pub state: AppState,
    pub focus: Focus,
    pub active_folder_id: Option<String>,
    pub selected_chat_id: Option<i64>,
    pub chat_scroll: usize,
    pub selected_msg_idx: Option<usize>,
    pub msg_scroll_from_bottom: usize,
    pub composer: TextInput,
    pub composer_mode: ComposerMode,
    pub search_mode: bool,
    pub search_input: TextInput,
    pub modal: Option<ActiveModal>,
    pub layout: UiLayout,
    pub options: TuiOptions,
    pub should_quit: bool,
    has_logged_in_once: bool,
    last_typing_sent: Option<(i64, Instant)>,
    clock: SystemClock,
    client: MaxClient,
    fb_tx: mpsc::UnboundedSender<UiFeedback>,
}

impl TuiApp {
    fn new(
        client: MaxClient,
        options: TuiOptions,
        fb_tx: mpsc::UnboundedSender<UiFeedback>,
    ) -> Self {
        let state = AppState::new(
            client.host().to_owned(),
            client.cache().clone(),
            client.connection_state(),
        );
        Self {
            state,
            focus: Focus::Chats,
            active_folder_id: None,
            selected_chat_id: None,
            chat_scroll: 0,
            selected_msg_idx: None,
            msg_scroll_from_bottom: 0,
            composer: TextInput::new(),
            composer_mode: ComposerMode::Normal,
            search_mode: false,
            search_input: TextInput::new(),
            modal: None,
            layout: UiLayout::default(),
            options,
            should_quit: false,
            has_logged_in_once: matches!(client.connection_state(), ConnectionState::Connected),
            last_typing_sent: None,
            clock: SystemClock,
            client,
            fb_tx,
        }
    }

    pub fn visible_chat_ids(&self) -> Vec<i64> {
        let cache = self.state.cache.read().unwrap();
        filtered_chat_ids(
            &cache,
            self.search_input.as_str(),
            self.active_folder_id.as_deref(),
        )
    }

    fn cycle_folder(&mut self, delta: isize, now: Instant) {
        let folder_ids: Vec<(Option<String>, String)> = {
            let cache = self.state.cache.read().unwrap();
            let mut list = vec![(None, "Все".to_owned())];
            for f in ordered_folders(&cache) {
                let label = match f.emoji.as_deref() {
                    Some(e) if !e.is_empty() => format!("{e} {}", f.title),
                    _ => f.title,
                };
                list.push((Some(f.id), label));
            }
            list
        };
        if folder_ids.len() <= 1 {
            self.state.set_notice("Папки чатов не настроены", now);
            return;
        }
        let current = folder_ids
            .iter()
            .position(|(id, _)| id == &self.active_folder_id)
            .unwrap_or(0) as isize;
        let len = folder_ids.len() as isize;
        let next = ((current + delta) % len + len) % len;
        let (next_id, next_label) = folder_ids[next as usize].clone();
        self.active_folder_id = next_id;
        self.chat_scroll = 0;
        self.ensure_chat_selection();
        self.state
            .set_notice(format!("Папка: {next_label}"), now);
    }

    fn ensure_chat_selection(&mut self) {
        let visible = self.visible_chat_ids();
        if visible.is_empty() {
            self.selected_chat_id = None;
            return;
        }
        let still_visible = self
            .selected_chat_id
            .map(|id| visible.contains(&id))
            .unwrap_or(false);
        if !still_visible {
            let first = visible[0];
            self.select_chat(first);
        }
    }

    fn select_chat(&mut self, chat_id: i64) {
        let changed = self.selected_chat_id != Some(chat_id);
        self.selected_chat_id = Some(chat_id);
        if changed {
            self.msg_scroll_from_bottom = 0;
            self.selected_msg_idx = self
                .state
                .cache
                .read()
                .unwrap()
                .messages
                .get(&chat_id)
                .and_then(|v| v.len().checked_sub(1));
            if !matches!(self.composer_mode, ComposerMode::Normal) {
                self.composer_mode = ComposerMode::Normal;
            }
        }
        self.ensure_initial_history(chat_id);
    }

    fn spawn_load_history(&self, chat_id: i64, from_ms: i64) {
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        tokio::spawn(async move {
            match client
                .messages()
                .history(chat_id, from_ms, HISTORY_PAGE_SIZE, 0)
                .await
            {
                Ok(_) => {
                    let _ = client.contacts().resolve_missing_from_cache().await;
                    let _ = fb_tx.send(UiFeedback::HistoryFinished);
                }
                Err(err) => {
                    client
                        .cache()
                        .write()
                        .unwrap()
                        .history_loading
                        .remove(&chat_id);
                    let _ = fb_tx.send(UiFeedback::Notice(format!(
                        "Ошибка загрузки истории: {err}"
                    )));
                }
            }
        });
    }

    fn spawn_load_all_chats(&mut self, now: Instant) {
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        self.state.set_notice("Загружаем полный список чатов...", now);
        tokio::spawn(async move {
            match client.chats().list_all_deduped(50).await {
                Ok(list) => {
                    let _ = client.contacts().resolve_missing_from_cache().await;
                    let _ = fb_tx.send(UiFeedback::Notice(format!(
                        "Список чатов обновлён (загружено: {})",
                        list.len()
                    )));
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!(
                        "Ошибка загрузки чатов: {err}"
                    )));
                }
            }
        });
    }

    fn ensure_initial_history(&mut self, chat_id: i64) {
        {
            let mut cache = self.state.cache.write().unwrap();
            if cache.history_loaded.contains(&chat_id) || cache.history_loading.contains(&chat_id) {
                return;
            }
            cache.history_loading.insert(chat_id);
        }
        let from_ms = self.clock.now_millis();
        self.spawn_load_history(chat_id, from_ms);
    }

    fn load_older_history(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let from_ms = {
            let mut cache = self.state.cache.write().unwrap();
            if cache.history_loading.contains(&chat_id) {
                return;
            }
            if cache.history_exhausted.contains(&chat_id) {
                drop(cache);
                self.state.set_notice("Достигнуто начало истории чата", now);
                return;
            }
            let oldest = cache
                .oldest_message_time(chat_id)
                .unwrap_or_else(|| self.clock.now_millis());
            cache.history_loading.insert(chat_id);
            oldest
        };
        self.state
            .set_notice("Загрузка более старых сообщений...", now);
        self.spawn_load_history(chat_id, from_ms);
    }

    fn mark_active_chat_read(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let (mark_ms, message_id) = {
            let cache = self.state.cache.read().unwrap();
            match cache.latest_confirmed_message(chat_id) {
                Some(msg) => (msg.time, (msg.id != 0).then_some(msg.id)),
                None => (self.clock.now_millis(), None),
            }
        };
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        tokio::spawn(async move {
            match client
                .messages()
                .mark_read(chat_id, mark_ms, message_id)
                .await
            {
                Ok(_) => {
                    let _ = fb_tx.send(UiFeedback::Notice("Чат отмечен прочитанным".into()));
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!("Ошибка прочтения: {err}")));
                }
            }
        });
        self.state.set_notice("Отправляем отметку прочтения...", now);
    }

    fn selected_message(&self) -> Option<Message> {
        let chat_id = self.selected_chat_id?;
        let cache = self.state.cache.read().unwrap();
        let list = cache.messages.get(&chat_id)?;
        let idx = self
            .selected_msg_idx
            .unwrap_or_else(|| list.len().saturating_sub(1));
        list.get(idx).map(|cm| cm.msg.clone())
    }

    fn react_with_emoji(&self, chat_id: i64, msg_id: i64, emoji: String, cancel: bool) {
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        tokio::spawn(async move {
            let res = if cancel {
                client.messages().cancel_reaction(chat_id, msg_id).await
            } else {
                client
                    .messages()
                    .react(chat_id, msg_id, emoji.clone())
                    .await
            };
            match res {
                Ok(_) => {
                    let notice = if cancel {
                        "Реакция снята".to_owned()
                    } else {
                        format!("Реакция {emoji} поставлена")
                    };
                    let _ = fb_tx.send(UiFeedback::Notice(notice));
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!("Ошибка реакции: {err}")));
                }
            }
        });
    }

    fn toggle_thumbs_up_reaction(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let Some(msg) = self.selected_message() else {
            self.state.set_notice("Нет выбранного сообщения", now);
            return;
        };
        if msg.id == 0 {
            self.state
                .set_notice("Сообщение ещё не подтверждено сервером", now);
            return;
        }
        let has_thumbs_up = msg
            .reaction_info
            .as_ref()
            .and_then(|r| r.your_reaction.as_ref())
            .map(|r| r.id == "👍")
            .unwrap_or(false);
        self.react_with_emoji(chat_id, msg.id, "👍".into(), has_thumbs_up);
    }

    fn open_reactions_modal(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let Some(msg) = self.selected_message() else {
            self.state.set_notice("Нет выбранного сообщения", now);
            return;
        };
        if msg.id == 0 {
            self.state
                .set_notice("Сообщение ещё не подтверждено сервером", now);
            return;
        }
        self.modal = Some(ActiveModal::Reactions {
            chat_id,
            message_id: msg.id,
            selected: 0,
        });
    }

    fn open_forward_modal(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let Some(msg) = self.selected_message() else {
            self.state.set_notice("Нет выбранного сообщения", now);
            return;
        };
        if msg.id == 0 {
            self.state
                .set_notice("Сообщение ещё не подтверждено сервером", now);
            return;
        }
        self.modal = Some(ActiveModal::Forward {
            from_chat_id: chat_id,
            message_id: msg.id,
            filter: TextInput::new(),
            selected: 0,
        });
    }

    fn open_search_modal(&mut self, initial_query: Option<String>, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let mut query = TextInput::new();
        let start_search = initial_query.is_some();
        if let Some(q) = initial_query {
            query.set_text(q);
        }
        let q_str = query.as_str().to_owned();
        self.modal = Some(ActiveModal::SearchMessages {
            chat_id,
            query,
            results: Vec::new(),
            selected: 0,
            loading: start_search,
            editing_query: !start_search,
        });
        if start_search {
            self.spawn_message_search(chat_id, q_str, now);
        }
    }

    fn spawn_message_search(&mut self, chat_id: i64, query: String, now: Instant) {
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        self.state.set_notice(format!("Поиск «{query}»..."), now);
        tokio::spawn(async move {
            match client.messages().search(chat_id, query.clone(), 30, None).await {
                Ok(resp) => {
                    let results = resp.result.into_iter().map(|h| h.message).collect();
                    let _ = fb_tx.send(UiFeedback::SearchResults {
                        chat_id,
                        query,
                        results,
                    });
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!("Ошибка поиска: {err}")));
                }
            }
        });
    }

    fn open_chat_info_modal(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let mut lines = Vec::new();
        let (chat_ref, chat_type) = {
            let cache = self.state.cache.read().unwrap();
            let title = cache.chat_title(chat_id);
            lines.push(format!("Название: {title}"));
            lines.push(format!("Chat ID: {chat_id}"));
            let mut ctype = String::new();
            if let Some(chat) = cache.chats.get(&chat_id) {
                ctype = chat.chat_type.clone();
                lines.push(format!("Тип: {}", chat.chat_type));
                lines.push(format!("Участников: {}", chat.participants_count.max(chat.participants.len() as i32)));
                lines.push(format!("Непрочитано: {}", chat.new_messages));
                if chat.last_mention_message_id > 0 {
                    lines.push(format!("Последнее упоминание: #{}", chat.last_mention_message_id));
                }
                if let Some(desc) = chat.description.as_deref().filter(|s| !s.is_empty()) {
                    lines.push(format!("Описание: {desc}"));
                }
                if let Some(pin) = &chat.pinned_message {
                    lines.push(format!("Закреп: #{} {}", pin.id, pin.preview()));
                }
            }
            if let Some(ps) = cache.pinned_states.get(&chat_id) {
                if let Some(count) = ps.total_pinned_messages_count {
                    lines.push(format!("Закрепов (state): {count}"));
                }
            }
            let cached_msgs = cache.messages.get(&chat_id).map(Vec::len).unwrap_or(0);
            lines.push(format!("Сообщений в кэше: {cached_msgs}"));
            (chat_id_ref_for(&cache, chat_id), ctype)
        };
        self.modal = Some(ActiveModal::ChatInfo { chat_id, lines });
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        let _ = now;
        tokio::spawn(async move {
            let mut extra = Vec::new();
            if let Ok(org) = client.chats().entity_org_info(chat_id).await {
                if let Some(o) = org.organization {
                    extra.push(format!(
                        "Организация: {} (id={})",
                        o.name.unwrap_or_else(|| "—".into()),
                        o.id
                    ));
                }
            }
            if chat_type.eq_ignore_ascii_case("CHANNEL")
                || chat_type.eq_ignore_ascii_case("CHAT")
            {
                if let Ok(ls) = client.chats().livestream_info(vec![chat_id]).await {
                    if !ls.live_streams.is_empty() {
                        extra.push(format!("Трансляции: {} (обновл. {})", ls.live_streams.len(), ls.live_streams[0].update_time));
                    }
                }
            }
            if let Ok(pins) = client.chats().get_pinned_states(vec![chat_ref]).await {
                if let Some(st) = pins.pinned_messages_states.first() {
                    if let Some(count) = st.total_pinned_messages_count {
                        extra.push(format!("Закреплено на сервере: {count}"));
                    }
                }
            }
            if !extra.is_empty() {
                let _ = fb_tx.send(UiFeedback::ChatInfoReady {
                    chat_id,
                    extra_lines: extra,
                });
            }
        });
    }

    fn request_pin_action(&mut self, action: PinnedAction, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let msg_ids = match action {
            PinnedAction::UnpinnedAll => Vec::new(),
            _ => {
                let Some(msg) = self.selected_message() else {
                    self.state.set_notice("Нет выбранного сообщения", now);
                    return;
                };
                if msg.id == 0 {
                    self.state
                        .set_notice("Сообщение ещё не подтверждено сервером", now);
                    return;
                }
                vec![msg.id]
            }
        };
        let chat_ref = chat_id_ref_for(&self.state.cache.read().unwrap(), chat_id);
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        tokio::spawn(async move {
            match client
                .chats()
                .update_pinned_messages(chat_ref, action, msg_ids, None, Some(true))
                .await
            {
                Ok(_) => {
                    let msg = match action {
                        PinnedAction::Pinned => "Сообщение закреплено",
                        PinnedAction::Unpinned => "Сообщение откреплено",
                        PinnedAction::UnpinnedAll => "Все сообщения откреплены",
                    };
                    let _ = fb_tx.send(UiFeedback::Notice(msg.into()));
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!("Ошибка закрепа: {err}")));
                }
            }
        });
    }

    fn request_transcribe(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let Some(msg) = self.selected_message() else {
            self.state.set_notice("Нет выбранного сообщения", now);
            return;
        };
        if msg.id == 0 {
            self.state
                .set_notice("Сообщение ещё не подтверждено сервером", now);
            return;
        }
        let Some(media_id) = transcribable_media_id(&msg) else {
            self.state
                .set_notice("В сообщении нет аудио/видео для расшифровки", now);
            return;
        };
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        self.state.set_notice("Запрашиваем расшифровку...", now);
        tokio::spawn(async move {
            match client.messages().transcribe(chat_id, msg.id, media_id).await {
                Ok(resp) => {
                    let notice = match resp.transcription {
                        Some(t) if !t.is_empty() => "Расшифровка готова".to_owned(),
                        _ => format!("Расшифровка в процессе (status={:?})", resp.status()),
                    };
                    let _ = fb_tx.send(UiFeedback::Notice(notice));
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!(
                        "Ошибка расшифровки: {err}"
                    )));
                }
            }
        });
    }

    fn request_msg_stats(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let Some(msg) = self.selected_message() else {
            self.state.set_notice("Нет выбранного сообщения", now);
            return;
        };
        if msg.id == 0 {
            self.state
                .set_notice("Сообщение ещё не подтверждено сервером", now);
            return;
        }
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        let msg_id = msg.id;
        tokio::spawn(async move {
            match client.messages().get_stats(chat_id, vec![msg_id]).await {
                Ok(resp) => {
                    let notice = match resp.stats.get(&msg_id) {
                        Some(Some(c)) => format!(
                            "#{msg_id}: просмотров {}, пересылок {}",
                            c.views, c.forwards
                        ),
                        _ => format!("#{msg_id}: статистика недоступна"),
                    };
                    let _ = fb_tx.send(UiFeedback::Notice(notice));
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!(
                        "Ошибка статистики: {err}"
                    )));
                }
            }
        });
        let _ = now;
    }

    fn request_stop_location(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let Some(msg) = self.selected_message() else {
            self.state.set_notice("Нет выбранного сообщения", now);
            return;
        };
        if msg.id == 0 {
            self.state
                .set_notice("Сообщение ещё не подтверждено сервером", now);
            return;
        }
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        let msg_id = msg.id;
        tokio::spawn(async move {
            match client.messages().stop_location(chat_id, msg_id).await {
                Ok(()) => {
                    let _ = fb_tx.send(UiFeedback::Notice(
                        "Трансляция геолокации остановлена".into(),
                    ));
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!(
                        "Ошибка остановки геолокации: {err}"
                    )));
                }
            }
        });
    }

    fn request_retry_outbox(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let Some(msg) = self.selected_message() else {
            self.state.set_notice("Нет выбранного сообщения", now);
            return;
        };
        let Some(cid) = msg.cid else {
            self.state
                .set_notice("У сообщения нет локального CID для повтора", now);
            return;
        };
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        tokio::spawn(async move {
            match client.messages().retry_outbox(chat_id, cid).await {
                Ok(true) => {
                    let _ = fb_tx.send(UiFeedback::Notice("Повторная отправка поставлена в очередь".into()));
                }
                Ok(false) => {
                    let _ = fb_tx.send(UiFeedback::Notice("В SQLite outbox не найдено сообщение (используйте --sqlite)".into()));
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!("Ошибка повтора: {err}")));
                }
            }
        });
    }

    fn spawn_send_media(
        &mut self,
        chat_id: i64,
        kind: &'static str,
        path: PathBuf,
        caption: Option<String>,
        encode: bool,
        now: Instant,
    ) {
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        self.state.set_notice(format!("Загрузка {kind}: {path:?}..."), now);
        tokio::spawn(async move {
            let bytes = match tokio::fs::read(&path).await {
                Ok(b) => b,
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!(
                        "Не удалось прочитать файл: {err}"
                    )));
                    return;
                }
            };
            let filename = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("media.bin")
                .to_owned();
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("bin")
                .to_owned();
            let res = match kind {
                "photo" => {
                    client
                        .media()
                        .upload_and_send_photo(chat_id, &filename, bytes, caption)
                        .await
                }
                "file" => {
                    client
                        .media()
                        .upload_and_send_file(chat_id, &filename, bytes, caption)
                        .await
                }
                "voice" if encode => {
                    client
                        .media()
                        .send_encoded_voice(chat_id, &bytes, &ext)
                        .await
                }
                "voice" => {
                    client
                        .media()
                        .send_voice(chat_id, &filename, bytes, None, None)
                        .await
                }
                "circle" if encode => {
                    client
                        .media()
                        .send_encoded_video_circle(chat_id, &bytes, &ext)
                        .await
                }
                "circle" => {
                    client
                        .media()
                        .send_video_circle(chat_id, &filename, bytes, None, None, None)
                        .await
                }
                _ => return,
            };
            match res {
                Ok(_) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!("Отправлено ({kind})")));
                }
                Err(err) => {
                    let _ = fb_tx.send(UiFeedback::Notice(format!(
                        "Ошибка отправки медиа: {err}"
                    )));
                }
            }
        });
    }

    fn execute_slash_command(&mut self, cmd: SlashCommand, now: Instant) {
        match cmd {
            SlashCommand::Help => {
                self.modal = Some(ActiveModal::Help);
            }
            SlashCommand::Info => self.open_chat_info_modal(now),
            SlashCommand::Read => self.mark_active_chat_read(now),
            SlashCommand::LoadChats => self.spawn_load_all_chats(now),
            SlashCommand::Search(query) => self.open_search_modal(Some(query), now),
            SlashCommand::SendPhoto { path, caption } => {
                if let Some(chat_id) = self.selected_chat_id {
                    self.spawn_send_media(chat_id, "photo", path, caption, false, now);
                }
            }
            SlashCommand::SendFile { path, caption } => {
                if let Some(chat_id) = self.selected_chat_id {
                    self.spawn_send_media(chat_id, "file", path, caption, false, now);
                }
            }
            SlashCommand::SendVoice { path, encode } => {
                if let Some(chat_id) = self.selected_chat_id {
                    self.spawn_send_media(chat_id, "voice", path, None, encode, now);
                }
            }
            SlashCommand::SendCircle { path, encode } => {
                if let Some(chat_id) = self.selected_chat_id {
                    self.spawn_send_media(chat_id, "circle", path, None, encode, now);
                }
            }
            SlashCommand::Forward {
                chat_id: from_chat,
                message_id,
                comment,
            } => {
                if let Some(target_chat) = self.selected_chat_id {
                    let client = self.client.clone();
                    let fb_tx = self.fb_tx.clone();
                    tokio::spawn(async move {
                        let mut builder = SendMessageBuilder::new(target_chat)
                            .forward(from_chat, message_id);
                        if let Some(text) = comment {
                            builder = builder.text(text);
                        }
                        match client.messages().send(builder).await {
                            Ok(_) => {
                                let _ = fb_tx.send(UiFeedback::Notice("Сообщение переслано".into()));
                            }
                            Err(err) => {
                                let _ = fb_tx.send(UiFeedback::Notice(format!(
                                    "Ошибка пересылки: {err}"
                                )));
                            }
                        }
                    });
                }
            }
            SlashCommand::Pin => self.request_pin_action(PinnedAction::Pinned, now),
            SlashCommand::Unpin => self.request_pin_action(PinnedAction::Unpinned, now),
            SlashCommand::UnpinAll => self.request_pin_action(PinnedAction::UnpinnedAll, now),
            SlashCommand::Transcribe => self.request_transcribe(now),
            SlashCommand::Stats => self.request_msg_stats(now),
            SlashCommand::StopLocation => self.request_stop_location(now),
            SlashCommand::Retry => self.request_retry_outbox(now),
            SlashCommand::Typing(value) => {
                self.options.send_typing = value.unwrap_or(!self.options.send_typing);
                let state_str = if self.options.send_typing {
                    "включена"
                } else {
                    "выключена"
                };
                self.state
                    .set_notice(format!("Индикация набора: {state_str}"), now);
            }
            SlashCommand::Leave => {
                if let Some(chat_id) = self.selected_chat_id {
                    let title = self.state.cache.read().unwrap().chat_title(chat_id);
                    self.modal = Some(ActiveModal::ConfirmLeave { chat_id, title });
                }
            }
            SlashCommand::Hide => {
                if let Some(chat_id) = self.selected_chat_id {
                    let client = self.client.clone();
                    let fb_tx = self.fb_tx.clone();
                    tokio::spawn(async move {
                        match client.chats().hide(chat_id).await {
                            Ok(()) => {
                                let _ = fb_tx.send(UiFeedback::Notice("Чат скрыт".into()));
                            }
                            Err(err) => {
                                let _ = fb_tx.send(UiFeedback::Notice(format!(
                                    "Ошибка скрытия чата: {err}"
                                )));
                            }
                        }
                    });
                }
            }
            SlashCommand::Clear { for_all } => {
                if let Some(chat_id) = self.selected_chat_id {
                    let title = self.state.cache.read().unwrap().chat_title(chat_id);
                    self.modal = Some(ActiveModal::ConfirmClear {
                        chat_id,
                        title,
                        for_all,
                    });
                }
            }
            SlashCommand::Quit => {
                self.should_quit = true;
            }
        }
    }

    fn start_reply(&mut self, now: Instant) {
        let Some(msg) = self.selected_message() else {
            self.state.set_notice("Нет сообщения для ответа", now);
            return;
        };
        if msg.id == 0 {
            self.state
                .set_notice("Дождитесь отправки сообщения перед ответом", now);
            return;
        }
        self.composer_mode = ComposerMode::Reply {
            message: Box::new(msg),
        };
        self.focus = Focus::Input;
    }

    fn start_edit(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let Some(msg) = self.selected_message() else {
            return;
        };
        if msg.id == 0 {
            self.state
                .set_notice("Сообщение ещё не подтверждено сервером", now);
            return;
        }
        let my_id = self.state.cache.read().unwrap().my_id;
        if msg.sender != my_id {
            self.state
                .set_notice("Можно редактировать только свои сообщения", now);
            return;
        }
        self.composer.set_text(msg.text);
        self.composer_mode = ComposerMode::Edit {
            chat_id,
            message_id: msg.id,
        };
        self.focus = Focus::Input;
    }

    fn start_delete(&mut self, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let Some(msg) = self.selected_message() else {
            return;
        };
        if msg.id == 0 {
            self.state
                .set_notice("Сообщение ещё не подтверждено сервером", now);
            return;
        }
        self.composer_mode = ComposerMode::ConfirmDelete {
            chat_id,
            message_id: msg.id,
        };
    }

    fn submit_composer(&mut self, now: Instant) {
        let raw = self.composer.take();
        let trimmed = raw.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }

        if matches!(self.composer_mode, ComposerMode::Normal) {
            match parse_slash_command(&trimmed) {
                ParseSlashResult::Command(cmd) => {
                    self.execute_slash_command(cmd, now);
                    return;
                }
                ParseSlashResult::Error(err) => {
                    self.state.set_notice(err, now);
                    self.composer.set_text(raw);
                    return;
                }
                ParseSlashResult::NotCommand => {}
            }
        }

        let text = if let Some(stripped) = trimmed.strip_prefix("//") {
            format!("/{stripped}")
        } else {
            trimmed
        };

        let Some(chat_id) = self.selected_chat_id else {
            self.state.set_notice("Сначала выберите чат", now);
            return;
        };

        let mode = std::mem::replace(&mut self.composer_mode, ComposerMode::Normal);
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();

        match mode {
            ComposerMode::Edit {
                chat_id: edit_chat_id,
                message_id,
            } => {
                let text_backup = text.clone();
                tokio::spawn(async move {
                    match client.messages().edit(edit_chat_id, message_id, text).await {
                        Ok(_) => {
                            let _ = fb_tx.send(UiFeedback::Notice(
                                "Сообщение отредактировано".to_owned(),
                            ));
                        }
                        Err(err) => {
                            let _ = fb_tx.send(UiFeedback::RestoreEditText {
                                chat_id: edit_chat_id,
                                message_id,
                                text: text_backup,
                            });
                            let _ = fb_tx.send(UiFeedback::Notice(format!(
                                "Ошибка редактирования: {err}"
                            )));
                        }
                    }
                });
            }
            ComposerMode::Reply { message } => {
                let now_ms = self.clock.now_millis();
                let reply_id = message.id;
                let cid = {
                    let mut cache = self.state.cache.write().unwrap();
                    let cid = cache.next_cid(now_ms);
                    cache.add_optimistic_message(
                        chat_id,
                        cid,
                        text.clone(),
                        now_ms,
                        Some(*message),
                    );
                    cid
                };
                self.msg_scroll_from_bottom = 0;
                self.select_latest_message();
                tokio::spawn(async move {
                    let builder = SendMessageBuilder::new(chat_id)
                        .cid(cid)
                        .text(text)
                        .reply_to(reply_id);
                    if let Err(err) = client.messages().send(builder).await {
                        let _ = fb_tx.send(UiFeedback::Notice(format!("Ошибка отправки: {err}")));
                    } else {
                        let _ = fb_tx.send(UiFeedback::DataUpdated);
                    }
                });
            }
            ComposerMode::Normal | ComposerMode::ConfirmDelete { .. } => {
                let now_ms = self.clock.now_millis();
                let cid = {
                    let mut cache = self.state.cache.write().unwrap();
                    let cid = cache.next_cid(now_ms);
                    cache.add_optimistic_message(chat_id, cid, text.clone(), now_ms, None);
                    cid
                };
                self.msg_scroll_from_bottom = 0;
                self.select_latest_message();
                tokio::spawn(async move {
                    let builder = SendMessageBuilder::new(chat_id).cid(cid).text(text);
                    if let Err(err) = client.messages().send(builder).await {
                        let _ = fb_tx.send(UiFeedback::Notice(format!("Ошибка отправки: {err}")));
                    } else {
                        let _ = fb_tx.send(UiFeedback::DataUpdated);
                    }
                });
            }
        }
        self.last_typing_sent = None;
    }

    fn select_latest_message(&mut self) {
        if let Some(chat_id) = self.selected_chat_id {
            self.selected_msg_idx = self
                .state
                .cache
                .read()
                .unwrap()
                .messages
                .get(&chat_id)
                .and_then(|v| v.len().checked_sub(1));
        }
    }

    fn maybe_send_typing(&mut self, now: Instant) {
        if !self.options.send_typing
            || matches!(self.composer_mode, ComposerMode::Edit { .. })
            || self.composer.as_str().starts_with('/')
        {
            return;
        }
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        if chat_id == 0 {
            return;
        }
        if let Some((last_chat, last_at)) = self.last_typing_sent {
            if last_chat == chat_id && now.duration_since(last_at) < TYPING_THROTTLE {
                return;
            }
        }
        self.last_typing_sent = Some((chat_id, now));
        let client = self.client.clone();
        tokio::spawn(async move {
            let _ = client.messages().typing(chat_id).await;
        });
    }

    fn clamp_selected_message(&mut self, prev_msg_count: usize) {
        self.ensure_chat_selection();
        if let Some(chat_id) = self.selected_chat_id {
            let new_count = self
                .state
                .cache
                .read()
                .unwrap()
                .messages
                .get(&chat_id)
                .map(Vec::len)
                .unwrap_or(0);
            if new_count == 0 {
                self.selected_msg_idx = None;
            } else if self.selected_msg_idx.is_none()
                || (self.msg_scroll_from_bottom == 0 && new_count > prev_msg_count)
            {
                self.selected_msg_idx = Some(new_count - 1);
            } else if let Some(idx) = self.selected_msg_idx {
                self.selected_msg_idx = Some(idx.min(new_count - 1));
            }
        }
    }

    fn handle_update(&mut self, update: Update, now: Instant) {
        let prev_msg_count = self
            .selected_chat_id
            .and_then(|id| {
                self.state
                    .cache
                    .read()
                    .unwrap()
                    .messages
                    .get(&id)
                    .map(Vec::len)
            })
            .unwrap_or(0);

        match &update {
            Update::ConnectionState(conn) => {
                self.state.connection = conn.clone();
                if let ConnectionState::Reconnecting { delay, reason } = conn {
                    self.state.set_notice(
                        format!("Переподключение через {}с: {reason}", delay.as_secs()),
                        now,
                    );
                }
            }
            Update::LoggedIn(_) => {
                let was_logged_in = self.has_logged_in_once;
                self.has_logged_in_once = true;
                self.state.connection = ConnectionState::Connected;
                self.spawn_resolve_contacts_and_presence();
                if was_logged_in {
                    let client = self.client.clone();
                    let fb_tx = self.fb_tx.clone();
                    let active_chat = self.selected_chat_id;
                    tokio::spawn(async move {
                        let _ = client.reconcile_after_lag(active_chat).await;
                        let _ = fb_tx.send(UiFeedback::DataUpdated);
                    });
                }
            }
            Update::NewMessage(_) | Update::ChatUpdated(_) => {
                if !self
                    .state
                    .cache
                    .read()
                    .unwrap()
                    .pending_contact_ids
                    .is_empty()
                {
                    let client = self.client.clone();
                    let fb_tx = self.fb_tx.clone();
                    tokio::spawn(async move {
                        if client
                            .contacts()
                            .resolve_missing_from_cache()
                            .await
                            .is_ok()
                        {
                            let _ = fb_tx.send(UiFeedback::DataUpdated);
                        }
                    });
                }
            }
            Update::MessagesDeletedRange(notif) => {
                if let Some(chat) = &notif.chat {
                    if Some(chat.id) == self.selected_chat_id {
                        self.state
                            .set_notice("Диапазон сообщений удалён", now);
                    }
                }
            }
            Update::PinnedMessagesUpdated { state, needs_resync } => {
                if *needs_resync {
                    let chat_ref = chat_id_ref_for(&self.state.cache.read().unwrap(), state.chat_id);
                    let client = self.client.clone();
                    let fb_tx = self.fb_tx.clone();
                    tokio::spawn(async move {
                        if client.chats().get_pinned_states(vec![chat_ref]).await.is_ok() {
                            let _ = fb_tx.send(UiFeedback::DataUpdated);
                        }
                    });
                }
            }
            Update::TranscriptionUpdated(notif) => {
                if notif.transcription.as_deref().is_some_and(|s| !s.is_empty()) {
                    self.state.set_notice("Получена расшифровка аудио", now);
                }
            }
            Update::IncomingCall(call) => {
                let caller = self
                    .state
                    .cache
                    .read()
                    .unwrap()
                    .contact_name(call.caller_id);
                self.state
                    .set_notice(format!("Входящий звонок: {caller}"), now);
            }
            // Privacy guards (GEO-02, GEO-03, GEO-07, CFG-04, BAN-03):
            // Never log/display coordinates, push tokens/hashes, or auto-send location/acks.
            Update::ConfigUpdated(_) => {
                self.state.set_notice("Настройки аккаунта обновлены", now);
            }
            Update::LocationUpdated(_) => {
                self.state
                    .set_notice("Получено обновление геолокации", now);
            }
            Update::LocationRequested(_) => {
                self.state.set_notice(
                    "Запрос геолокации отклонён (автоотправка отключена)",
                    now,
                );
            }
            Update::OutboxConfirmed { .. } => {}
            Update::OutboxFailed {
                reason, permanent, ..
            } => {
                let text = if *permanent {
                    format!("Ошибка отправки: {reason}")
                } else {
                    format!("Не подтверждено: {reason} (x — повтор)")
                };
                self.state.set_notice(text, now);
            }
            Update::StorageError { operation, error } => {
                self.state
                    .set_notice(format!("Ошибка хранилища ({operation}): {error}"), now);
            }
            Update::SessionExpired => {
                self.state
                    .set_notice("Токен сессии истёк; выполните max-cli auth", now);
            }
            Update::Error { error, .. } => {
                self.state.set_notice(error.clone(), now);
            }
            _ => {}
        }

        self.clamp_selected_message(prev_msg_count);
    }

    fn spawn_resolve_contacts_and_presence(&self) {
        let client = self.client.clone();
        let fb_tx = self.fb_tx.clone();
        tokio::spawn(async move {
            let _ = client.contacts().resolve_missing_from_cache().await;
            let _ = client.contacts().presence(Vec::new()).await;
            let _ = fb_tx.send(UiFeedback::DataUpdated);
        });
    }

    fn handle_feedback(&mut self, fb: UiFeedback, now: Instant) {
        let prev_msg_count = self
            .selected_chat_id
            .and_then(|id| {
                self.state
                    .cache
                    .read()
                    .unwrap()
                    .messages
                    .get(&id)
                    .map(Vec::len)
            })
            .unwrap_or(0);
        match fb {
            UiFeedback::Notice(msg) => {
                if let Some(ActiveModal::SearchMessages { loading, .. }) = self.modal.as_mut() {
                    *loading = false;
                }
                self.state.set_notice(msg, now);
            }
            UiFeedback::HistoryFinished | UiFeedback::DataUpdated => {}
            UiFeedback::SearchResults {
                chat_id,
                query,
                results,
            } => {
                let count = results.len();
                if let Some(ActiveModal::SearchMessages {
                    chat_id: m_chat,
                    results: m_results,
                    selected,
                    loading,
                    editing_query,
                    ..
                }) = self.modal.as_mut()
                {
                    if *m_chat == chat_id {
                        *m_results = results;
                        *selected = 0;
                        *loading = false;
                        *editing_query = false;
                    }
                }
                self.state
                    .set_notice(format!("Найдено по «{query}»: {count}"), now);
            }
            UiFeedback::ChatInfoReady {
                chat_id,
                extra_lines,
            } => {
                if let Some(ActiveModal::ChatInfo {
                    chat_id: m_chat,
                    lines,
                }) = self.modal.as_mut()
                {
                    if *m_chat == chat_id {
                        lines.extend(extra_lines);
                    }
                }
            }
            UiFeedback::RestoreEditText {
                chat_id,
                message_id,
                text,
            } => {
                if self.composer.is_empty() && matches!(self.composer_mode, ComposerMode::Normal) {
                    self.composer.set_text(text);
                    self.composer_mode = ComposerMode::Edit {
                        chat_id,
                        message_id,
                    };
                }
            }
        }
        self.clamp_selected_message(prev_msg_count);
    }

    fn handle_modal_key(&mut self, key: KeyEvent, now: Instant) -> bool {
        let Some(modal) = self.modal.take() else {
            return false;
        };
        match modal {
            ActiveModal::Help => {
                if !matches!(
                    key.code,
                    KeyCode::Esc | KeyCode::Enter | KeyCode::F(1) | KeyCode::Char('?' | 'q' | 'Q')
                ) {
                    self.modal = Some(ActiveModal::Help);
                }
            }
            ActiveModal::ChatInfo { chat_id, lines } => {
                if !matches!(
                    key.code,
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('i' | 'I' | 'ш' | 'Ш' | 'q' | 'Q')
                ) {
                    self.modal = Some(ActiveModal::ChatInfo { chat_id, lines });
                }
            }
            ActiveModal::Reactions {
                chat_id,
                message_id,
                mut selected,
            } => match key.code {
                KeyCode::Esc => {}
                KeyCode::Left | KeyCode::Up => {
                    selected = if selected == 0 {
                        QUICK_REACTIONS.len() - 1
                    } else {
                        selected - 1
                    };
                    self.modal = Some(ActiveModal::Reactions {
                        chat_id,
                        message_id,
                        selected,
                    });
                }
                KeyCode::Right | KeyCode::Down => {
                    selected = (selected + 1) % QUICK_REACTIONS.len();
                    self.modal = Some(ActiveModal::Reactions {
                        chat_id,
                        message_id,
                        selected,
                    });
                }
                KeyCode::Enter => {
                    let emoji = QUICK_REACTIONS[selected].to_owned();
                    self.react_with_emoji(chat_id, message_id, emoji, false);
                }
                KeyCode::Char('c' | 'C' | 'с' | 'С' | '0') => {
                    self.react_with_emoji(chat_id, message_id, String::new(), true);
                }
                KeyCode::Char(d) if ('1'..='8').contains(&d) => {
                    let idx = (d as u8 - b'1') as usize;
                    if let Some(&emoji) = QUICK_REACTIONS.get(idx) {
                        self.react_with_emoji(chat_id, message_id, emoji.to_owned(), false);
                    }
                }
                _ => {
                    self.modal = Some(ActiveModal::Reactions {
                        chat_id,
                        message_id,
                        selected,
                    });
                }
            },
            ActiveModal::Forward {
                from_chat_id,
                message_id,
                mut filter,
                mut selected,
            } => {
                let candidates = self
                    .state
                    .cache
                    .read()
                    .unwrap()
                    .sorted_chat_ids(filter.as_str());
                match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Up => {
                        selected = selected.saturating_sub(1);
                        self.modal = Some(ActiveModal::Forward {
                            from_chat_id,
                            message_id,
                            filter,
                            selected,
                        });
                    }
                    KeyCode::Down => {
                        if !candidates.is_empty() {
                            selected = (selected + 1).min(candidates.len() - 1);
                        }
                        self.modal = Some(ActiveModal::Forward {
                            from_chat_id,
                            message_id,
                            filter,
                            selected,
                        });
                    }
                    KeyCode::Backspace => {
                        filter.backspace();
                        selected = 0;
                        self.modal = Some(ActiveModal::Forward {
                            from_chat_id,
                            message_id,
                            filter,
                            selected,
                        });
                    }
                    KeyCode::Enter => {
                        if let Some(&target_chat) = candidates.get(selected) {
                            let client = self.client.clone();
                            let fb_tx = self.fb_tx.clone();
                            tokio::spawn(async move {
                                let builder = SendMessageBuilder::new(target_chat)
                                    .forward(from_chat_id, message_id);
                                match client.messages().send(builder).await {
                                    Ok(_) => {
                                        let _ = fb_tx.send(UiFeedback::Notice(
                                            "Сообщение переслано".into(),
                                        ));
                                    }
                                    Err(err) => {
                                        let _ = fb_tx.send(UiFeedback::Notice(format!(
                                            "Ошибка пересылки: {err}"
                                        )));
                                    }
                                }
                            });
                        }
                    }
                    KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        filter.insert_char(ch);
                        selected = 0;
                        self.modal = Some(ActiveModal::Forward {
                            from_chat_id,
                            message_id,
                            filter,
                            selected,
                        });
                    }
                    _ => {
                        self.modal = Some(ActiveModal::Forward {
                            from_chat_id,
                            message_id,
                            filter,
                            selected,
                        });
                    }
                }
            }
            ActiveModal::SearchMessages {
                chat_id,
                mut query,
                results,
                mut selected,
                mut loading,
                mut editing_query,
            } => match key.code {
                KeyCode::Esc => {}
                KeyCode::Tab => {
                    editing_query = !editing_query;
                    self.modal = Some(ActiveModal::SearchMessages {
                        chat_id,
                        query,
                        results,
                        selected,
                        loading,
                        editing_query,
                    });
                }
                KeyCode::Enter if editing_query => {
                    let q = query.as_str().trim().to_owned();
                    if !q.is_empty() {
                        loading = true;
                        self.modal = Some(ActiveModal::SearchMessages {
                            chat_id,
                            query,
                            results,
                            selected,
                            loading,
                            editing_query,
                        });
                        self.spawn_message_search(chat_id, q, now);
                    } else {
                        self.modal = Some(ActiveModal::SearchMessages {
                            chat_id,
                            query,
                            results,
                            selected,
                            loading,
                            editing_query,
                        });
                    }
                }
                KeyCode::Enter => {
                    if let Some(hit) = results.get(selected) {
                        let target_id = hit.id;
                        let found_idx = self
                            .state
                            .cache
                            .read()
                            .unwrap()
                            .messages
                            .get(&chat_id)
                            .and_then(|list| list.iter().position(|cm| cm.msg.id == target_id));
                        if let Some(idx) = found_idx {
                            self.selected_msg_idx = Some(idx);
                            self.focus = Focus::Messages;
                            self.state
                                .set_notice(format!("Переход к #{target_id}"), now);
                        } else {
                            self.state.set_notice(
                                format!(
                                    "Найдено #{target_id} (не в кэше; нажмите PgUp для подгрузки истории)"
                                ),
                                now,
                            );
                        }
                    }
                }
                KeyCode::Up if !editing_query => {
                    selected = selected.saturating_sub(1);
                    self.modal = Some(ActiveModal::SearchMessages {
                        chat_id,
                        query,
                        results,
                        selected,
                        loading,
                        editing_query,
                    });
                }
                KeyCode::Down => {
                    if editing_query && !results.is_empty() {
                        editing_query = false;
                    } else if !results.is_empty() {
                        selected = (selected + 1).min(results.len() - 1);
                    }
                    self.modal = Some(ActiveModal::SearchMessages {
                        chat_id,
                        query,
                        results,
                        selected,
                        loading,
                        editing_query,
                    });
                }
                KeyCode::Backspace if editing_query => {
                    query.backspace();
                    self.modal = Some(ActiveModal::SearchMessages {
                        chat_id,
                        query,
                        results,
                        selected,
                        loading,
                        editing_query,
                    });
                }
                KeyCode::Char(ch)
                    if editing_query && !key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    query.insert_char(ch);
                    self.modal = Some(ActiveModal::SearchMessages {
                        chat_id,
                        query,
                        results,
                        selected,
                        loading,
                        editing_query,
                    });
                }
                _ => {
                    self.modal = Some(ActiveModal::SearchMessages {
                        chat_id,
                        query,
                        results,
                        selected,
                        loading,
                        editing_query,
                    });
                }
            },
            ActiveModal::ConfirmLeave { chat_id, title } => match key.code {
                KeyCode::Enter | KeyCode::Char('y' | 'Y' | 'н' | 'Н') => {
                    let client = self.client.clone();
                    let fb_tx = self.fb_tx.clone();
                    tokio::spawn(async move {
                        match client.chats().leave(chat_id).await {
                            Ok(()) => {
                                let _ = fb_tx.send(UiFeedback::Notice(format!(
                                    "Вы покинули «{title}»"
                                )));
                            }
                            Err(err) => {
                                let _ = fb_tx.send(UiFeedback::Notice(format!(
                                    "Ошибка выхода из чата: {err}"
                                )));
                            }
                        }
                    });
                }
                KeyCode::Esc | KeyCode::Char('n' | 'N' | 'т' | 'Т') => {
                    self.state.set_notice("Выход отменён", now);
                }
                _ => {
                    self.modal = Some(ActiveModal::ConfirmLeave { chat_id, title });
                }
            },
            ActiveModal::ConfirmClear {
                chat_id,
                title,
                for_all,
            } => match key.code {
                KeyCode::Enter | KeyCode::Char('y' | 'Y' | 'н' | 'Н') => {
                    let last_event_time = self
                        .state
                        .cache
                        .read()
                        .unwrap()
                        .chats
                        .get(&chat_id)
                        .map(|c| c.last_event_time)
                        .unwrap_or_else(|| self.clock.now_millis());
                    let client = self.client.clone();
                    let fb_tx = self.fb_tx.clone();
                    tokio::spawn(async move {
                        match client.chats().clear(chat_id, last_event_time, for_all).await {
                            Ok(()) => {
                                let _ = fb_tx.send(UiFeedback::Notice(format!(
                                    "История «{title}» очищена"
                                )));
                            }
                            Err(err) => {
                                let _ = fb_tx.send(UiFeedback::Notice(format!(
                                    "Ошибка очистки истории: {err}"
                                )));
                            }
                        }
                    });
                }
                KeyCode::Esc | KeyCode::Char('n' | 'N' | 'т' | 'Т') => {
                    self.state.set_notice("Очистка отменена", now);
                }
                _ => {
                    self.modal = Some(ActiveModal::ConfirmClear {
                        chat_id,
                        title,
                        for_all,
                    });
                }
            },
        }
        true
    }

    fn handle_key(&mut self, key: KeyEvent, now: Instant) {
        if key.kind == KeyEventKind::Release {
            return;
        }

        if key.code == KeyCode::F(5) {
            self.client.reconnect();
            self.state.set_notice("Переподключение...", now);
            return;
        }
        if key.code == KeyCode::F(1) {
            if matches!(self.modal, Some(ActiveModal::Help)) {
                self.modal = None;
            } else {
                self.modal = Some(ActiveModal::Help);
            }
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('q' | 'Q' | 'й' | 'Й' | 'c' | 'C' | 'с' | 'С') => {
                    self.should_quit = true;
                    return;
                }
                KeyCode::Char('u' | 'U' | 'г' | 'Г') => {
                    self.load_older_history(now);
                    return;
                }
                KeyCode::Char('r' | 'R' | 'к' | 'К') => {
                    self.start_reply(now);
                    return;
                }
                KeyCode::Char('f' | 'F' | 'а' | 'А') => {
                    self.open_search_modal(None, now);
                    return;
                }
                KeyCode::Char('l' | 'L' | 'д' | 'Д') => {
                    self.spawn_load_all_chats(now);
                    return;
                }
                KeyCode::Char('t' | 'T' | 'е' | 'Е') => {
                    self.options.send_typing = !self.options.send_typing;
                    let s = if self.options.send_typing {
                        "включена"
                    } else {
                        "выключена"
                    };
                    self.state
                        .set_notice(format!("Индикация набора: {s}"), now);
                    return;
                }
                _ => {}
            }
        }

        if self.handle_modal_key(key, now) {
            return;
        }

        if let ComposerMode::ConfirmDelete {
            chat_id,
            message_id,
        } = self.composer_mode
        {
            match key.code {
                KeyCode::Enter | KeyCode::Char('y' | 'Y' | 'н' | 'Н') => {
                    self.composer_mode = ComposerMode::Normal;
                    let client = self.client.clone();
                    let fb_tx = self.fb_tx.clone();
                    tokio::spawn(async move {
                        match client.messages().delete(chat_id, vec![message_id], false).await {
                            Ok(_) => {
                                let _ = fb_tx.send(UiFeedback::Notice("Сообщение удалено".into()));
                            }
                            Err(err) => {
                                let _ = fb_tx
                                    .send(UiFeedback::Notice(format!("Ошибка удаления: {err}")));
                            }
                        }
                    });
                }
                KeyCode::Char('m' | 'M' | 'ь' | 'Ь') => {
                    self.composer_mode = ComposerMode::Normal;
                    let client = self.client.clone();
                    let fb_tx = self.fb_tx.clone();
                    tokio::spawn(async move {
                        match client.messages().delete(chat_id, vec![message_id], true).await {
                            Ok(_) => {
                                let _ = fb_tx
                                    .send(UiFeedback::Notice("Сообщение удалено у вас".into()));
                            }
                            Err(err) => {
                                let _ = fb_tx
                                    .send(UiFeedback::Notice(format!("Ошибка удаления: {err}")));
                            }
                        }
                    });
                }
                KeyCode::Esc | KeyCode::Char('n' | 'N' | 'т' | 'Т') => {
                    self.composer_mode = ComposerMode::Normal;
                    self.state.set_notice("Удаление отменено", now);
                }
                _ => {}
            }
            return;
        }

        if self.search_mode {
            match key.code {
                KeyCode::Esc => {
                    self.search_mode = false;
                    self.search_input.clear();
                    self.ensure_chat_selection();
                }
                KeyCode::Enter => {
                    self.search_mode = false;
                    self.ensure_chat_selection();
                    if self.selected_chat_id.is_some() {
                        self.focus = Focus::Input;
                    }
                }
                KeyCode::Backspace => {
                    self.search_input.backspace();
                    self.ensure_chat_selection();
                }
                KeyCode::Delete => {
                    self.search_input.delete();
                    self.ensure_chat_selection();
                }
                KeyCode::Left => self.search_input.move_left(),
                KeyCode::Right => self.search_input.move_right(),
                KeyCode::Home => self.search_input.move_home(),
                KeyCode::End => self.search_input.move_end(),
                KeyCode::Down => {
                    self.search_mode = false;
                    self.focus = Focus::Chats;
                    self.move_chat_selection(1);
                }
                KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.search_input.insert_char(ch);
                    self.ensure_chat_selection();
                }
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Tab => {
                self.focus = self.focus.next();
                if self.focus == Focus::Messages && self.selected_msg_idx.is_none() {
                    self.select_latest_message();
                }
                return;
            }
            KeyCode::BackTab => {
                self.focus = self.focus.prev();
                if self.focus == Focus::Messages && self.selected_msg_idx.is_none() {
                    self.select_latest_message();
                }
                return;
            }
            _ => {}
        }

        match self.focus {
            Focus::Chats => self.handle_chats_key(key, now),
            Focus::Input => self.handle_input_key(key, now),
            Focus::Messages => self.handle_messages_key(key, now),
        }
    }

    fn handle_chats_key(&mut self, key: KeyEvent, now: Instant) {
        match key.code {
            KeyCode::Up => self.move_chat_selection(-1),
            KeyCode::Down => self.move_chat_selection(1),
            KeyCode::PageUp => self.move_chat_selection(-8),
            KeyCode::PageDown => self.move_chat_selection(8),
            KeyCode::Home => {
                if let Some(&first) = self.visible_chat_ids().first() {
                    self.select_chat(first);
                }
            }
            KeyCode::End => {
                if let Some(&last) = self.visible_chat_ids().last() {
                    self.select_chat(last);
                }
            }
            KeyCode::Enter => {
                if let Some(id) = self.selected_chat_id {
                    self.select_chat(id);
                    self.focus = Focus::Input;
                }
            }
            KeyCode::Char('[' | 'х') => self.cycle_folder(-1, now),
            KeyCode::Char(']' | 'ъ') => self.cycle_folder(1, now),
            KeyCode::Char('/' | '.') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                if key.code == KeyCode::Char('/') {
                    self.search_mode = true;
                }
            }
            KeyCode::Char('?' ) => {
                self.modal = Some(ActiveModal::Help);
            }
            KeyCode::Char('i' | 'I' | 'ш' | 'Ш') => {
                self.open_chat_info_modal(now);
            }
            KeyCode::Esc => {
                if !self.search_input.is_empty() {
                    self.search_input.clear();
                    self.ensure_chat_selection();
                } else if self.active_folder_id.is_some() {
                    self.active_folder_id = None;
                    self.ensure_chat_selection();
                    self.state.set_notice("Папка: Все", now);
                }
            }
            KeyCode::Char('m' | 'M' | 'ь' | 'Ь') => {
                self.mark_active_chat_read(now);
            }
            _ => {}
        }
    }

    fn handle_input_key(&mut self, key: KeyEvent, now: Instant) {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('j') => {
                    self.composer.insert_newline();
                    return;
                }
                KeyCode::Char('w' | 'W' | 'ц' | 'Ц') => {
                    self.composer.delete_prev_word();
                    return;
                }
                KeyCode::Char('a' | 'A' | 'ф' | 'Ф') => {
                    self.composer.move_home();
                    return;
                }
                KeyCode::Char('e' | 'E' | 'у' | 'У') => {
                    self.composer.move_end();
                    return;
                }
                KeyCode::Char('k' | 'K' | 'л' | 'Л') => {
                    self.composer.kill_to_end();
                    return;
                }
                KeyCode::Left => {
                    self.composer.move_word_left();
                    return;
                }
                KeyCode::Right => {
                    self.composer.move_word_right();
                    return;
                }
                KeyCode::Backspace => {
                    self.composer.delete_prev_word();
                    return;
                }
                _ => {}
            }
        }
        if key.modifiers.contains(KeyModifiers::ALT) {
            if matches!(key.code, KeyCode::Char('u' | 'U' | 'г' | 'Г')) {
                self.composer.kill_to_start();
                return;
            }
        }

        match key.code {
            KeyCode::Enter => {
                if key.modifiers.contains(KeyModifiers::ALT)
                    || key.modifiers.contains(KeyModifiers::SHIFT)
                {
                    self.composer.insert_newline();
                } else {
                    self.submit_composer(now);
                }
            }
            KeyCode::Esc => {
                if !matches!(self.composer_mode, ComposerMode::Normal) {
                    if matches!(self.composer_mode, ComposerMode::Edit { .. }) {
                        self.composer.clear();
                    }
                    self.composer_mode = ComposerMode::Normal;
                } else {
                    self.focus = Focus::Chats;
                }
            }
            KeyCode::Backspace => {
                self.composer.backspace();
            }
            KeyCode::Delete => {
                self.composer.delete();
            }
            KeyCode::Left => self.composer.move_left(),
            KeyCode::Right => self.composer.move_right(),
            KeyCode::Up => {
                self.composer.move_up();
            }
            KeyCode::Down => {
                self.composer.move_down();
            }
            KeyCode::Home => self.composer.move_home(),
            KeyCode::End => self.composer.move_end(),
            KeyCode::PageUp => {
                self.msg_scroll_from_bottom = self.msg_scroll_from_bottom.saturating_add(6);
            }
            KeyCode::PageDown => {
                self.msg_scroll_from_bottom = self.msg_scroll_from_bottom.saturating_sub(6);
            }
            KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.composer.insert_char(ch);
                self.maybe_send_typing(now);
            }
            _ => {}
        }
    }

    fn handle_messages_key(&mut self, key: KeyEvent, now: Instant) {
        match key.code {
            KeyCode::Up => self.move_message_selection(-1, now),
            KeyCode::Down => self.move_message_selection(1, now),
            KeyCode::PageUp => {
                if self.selected_msg_idx == Some(0) {
                    self.load_older_history(now);
                } else {
                    self.move_message_selection(-10, now);
                }
            }
            KeyCode::PageDown => self.move_message_selection(10, now),
            KeyCode::Home => {
                if self.selected_msg_idx == Some(0) {
                    self.load_older_history(now);
                } else if self.selected_chat_id.is_some() {
                    self.selected_msg_idx = Some(0);
                }
            }
            KeyCode::End => {
                self.msg_scroll_from_bottom = 0;
                self.select_latest_message();
            }
            KeyCode::Char('[' | 'х') => self.cycle_folder(-1, now),
            KeyCode::Char(']' | 'ъ') => self.cycle_folder(1, now),
            KeyCode::Char('r' | 'R' | 'к' | 'К') => self.start_reply(now),
            KeyCode::Char('e' | 'E' | 'у' | 'У') => self.start_edit(now),
            KeyCode::Char('d' | 'D' | 'в' | 'В') => self.start_delete(now),
            KeyCode::Char('f' | 'F' | 'а' | 'А') => self.open_forward_modal(now),
            KeyCode::Char('L' | 'a' | 'A' | 'ф' | 'Ф') => self.open_reactions_modal(now),
            KeyCode::Char('l' | 'д') => self.toggle_thumbs_up_reaction(now),
            KeyCode::Char('p' | 'P' | 'з' | 'З') => {
                self.request_pin_action(PinnedAction::Pinned, now);
            }
            KeyCode::Char('t' | 'T' | 'е' | 'Е') => self.request_transcribe(now),
            KeyCode::Char('x' | 'X' | 'ч' | 'Ч') => self.request_retry_outbox(now),
            KeyCode::Char('s' | 'S' | 'ы' | 'Ы') => self.open_search_modal(None, now),
            KeyCode::Char('i' | 'I' | 'ш' | 'Ш') => self.open_chat_info_modal(now),
            KeyCode::Char('m' | 'M' | 'ь' | 'Ь') => self.mark_active_chat_read(now),
            KeyCode::Char('?') => self.modal = Some(ActiveModal::Help),
            KeyCode::Enter => self.focus = Focus::Input,
            KeyCode::Esc => self.focus = Focus::Chats,
            _ => {}
        }
    }

    fn move_chat_selection(&mut self, delta: isize) {
        let visible = self.visible_chat_ids();
        if visible.is_empty() {
            return;
        }
        let current = self
            .selected_chat_id
            .and_then(|id| visible.iter().position(|&c| c == id))
            .unwrap_or(0);
        let next = (current as isize + delta).clamp(0, (visible.len() - 1) as isize) as usize;
        self.select_chat(visible[next]);
    }

    fn move_message_selection(&mut self, delta: isize, now: Instant) {
        let Some(chat_id) = self.selected_chat_id else {
            return;
        };
        let len = self
            .state
            .cache
            .read()
            .unwrap()
            .messages
            .get(&chat_id)
            .map(Vec::len)
            .unwrap_or(0);
        if len == 0 {
            return;
        }
        let current = self.selected_msg_idx.unwrap_or(len - 1);
        if delta < 0 && current == 0 {
            self.load_older_history(now);
            return;
        }
        let next = (current as isize + delta).clamp(0, (len - 1) as isize) as usize;
        self.selected_msg_idx = Some(next);
        if next == len - 1 {
            self.msg_scroll_from_bottom = 0;
        }
    }

    fn handle_mouse(&mut self, mouse: MouseEvent) {
        let col = mouse.column;
        let row = mouse.row;
        let in_rect = |r: ratatui::layout::Rect| {
            col >= r.x && col < r.x + r.width && row >= r.y && row < r.y + r.height
        };

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if in_rect(self.layout.chat_list_inner) {
                    self.focus = Focus::Chats;
                    let rel_row = (row - self.layout.chat_list_inner.y) as usize;
                    let slot = rel_row / 2;
                    let idx = self.layout.chat_scroll_offset + slot;
                    let visible = self.visible_chat_ids();
                    if let Some(&chat_id) = visible.get(idx) {
                        self.select_chat(chat_id);
                    }
                } else if in_rect(self.layout.input_area) {
                    self.focus = Focus::Input;
                } else if in_rect(self.layout.messages_area) {
                    self.focus = Focus::Messages;
                    if self.selected_msg_idx.is_none() {
                        self.select_latest_message();
                    }
                }
            }
            MouseEventKind::ScrollUp => {
                if in_rect(self.layout.chat_list_inner) {
                    self.move_chat_selection(-1);
                } else if in_rect(self.layout.messages_area) {
                    self.msg_scroll_from_bottom = self.msg_scroll_from_bottom.saturating_add(3);
                }
            }
            MouseEventKind::ScrollDown => {
                if in_rect(self.layout.chat_list_inner) {
                    self.move_chat_selection(1);
                } else if in_rect(self.layout.messages_area) {
                    self.msg_scroll_from_bottom = self.msg_scroll_from_bottom.saturating_sub(3);
                }
            }
            _ => {}
        }
    }
}

struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    mouse_enabled: bool,
}

impl TerminalGuard {
    fn enter(mouse_enabled: bool) -> io::Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        if mouse_enabled {
            execute!(stdout, EnableMouseCapture)?;
        }
        let backend = CrosstermBackend::new(stdout);
        let mut terminal = Terminal::new(backend)?;
        terminal.clear()?;
        Ok(Self {
            terminal,
            mouse_enabled,
        })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        if self.mouse_enabled {
            let _ = execute!(self.terminal.backend_mut(), DisableMouseCapture);
        }
        let _ = execute!(self.terminal.backend_mut(), LeaveAlternateScreen);
        let _ = self.terminal.show_cursor();
    }
}

fn install_panic_hook(mouse_enabled: bool) {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        if mouse_enabled {
            let _ = execute!(stdout, DisableMouseCapture);
        }
        let _ = execute!(stdout, LeaveAlternateScreen);
        prev_hook(info);
    }));
}

/// Launch the interactive ratatui messenger loop powered by `MaxClient`.
pub async fn run_tui(
    client: MaxClient,
    options: TuiOptions,
) -> Result<(), Box<dyn std::error::Error>> {
    install_panic_hook(options.mouse);
    let mut guard = TerminalGuard::enter(options.mouse)?;

    let (fb_tx, mut fb_rx) = mpsc::unbounded_channel();
    let mut updates = client.subscribe();
    let mut app = TuiApp::new(client.clone(), options, fb_tx);
    app.ensure_chat_selection();
    app.spawn_resolve_contacts_and_presence();

    let mut term_events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_millis(500));

    loop {
        let now = Instant::now();
        app.state.prune_expired(now);
        guard.terminal.draw(|frame| ui::render(frame, &mut app, now))?;

        if app.should_quit {
            break;
        }

        tokio::select! {
            res = updates.recv() => {
                match res {
                    Ok(update) => {
                        app.handle_update(update, Instant::now());
                        while let Ok(more) = updates.try_recv() {
                            app.handle_update(more, Instant::now());
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        let client = app.client.clone();
                        let fb_tx = app.fb_tx.clone();
                        let active_chat = app.selected_chat_id;
                        app.state.set_notice(
                            format!("Пропущено событий ({skipped}), синхронизация..."),
                            Instant::now(),
                        );
                        tokio::spawn(async move {
                            match client.reconcile_after_lag(active_chat).await {
                                Ok(()) => {
                                    let _ = fb_tx.send(UiFeedback::DataUpdated);
                                }
                                Err(err) => {
                                    let _ = fb_tx.send(UiFeedback::Notice(format!(
                                        "Ошибка синхронизации: {err}"
                                    )));
                                }
                            }
                        });
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        app.state.set_notice("Сетевой поток остановлен", Instant::now());
                        break;
                    }
                }
            }
            maybe_fb = fb_rx.recv() => {
                if let Some(fb) = maybe_fb {
                    app.handle_feedback(fb, Instant::now());
                    while let Ok(more) = fb_rx.try_recv() {
                        app.handle_feedback(more, Instant::now());
                    }
                }
            }
            maybe_ev = term_events.next() => {
                match maybe_ev {
                    Some(Ok(Event::Key(key))) => {
                        app.handle_key(key, Instant::now());
                    }
                    Some(Ok(Event::Mouse(mouse))) if options.mouse => {
                        app.handle_mouse(mouse);
                    }
                    Some(Ok(Event::Resize(_, _))) => {}
                    Some(Err(_)) | None => break,
                    _ => {}
                }
            }
            _ = tick.tick() => {}
        }
    }

    drop(guard);
    client.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod navigation_tests {
    use super::Focus;

    #[test]
    fn tab_visits_each_panel_and_wraps_back_to_chats() {
        let start = Focus::Chats;
        let input = start.next();
        let messages = input.next();

        assert_eq!(input, Focus::Input);
        assert_eq!(messages, Focus::Messages);
        assert_eq!(messages.next(), start);
    }

    #[test]
    fn backtab_reverses_tab_from_every_panel() {
        for focus in [Focus::Chats, Focus::Input, Focus::Messages] {
            assert_eq!(focus.next().prev(), focus);
            assert_eq!(focus.prev().next(), focus);
        }
    }
}
