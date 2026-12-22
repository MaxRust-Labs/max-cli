use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use max_proto::payload::{Chat, ChatIdRef, Folder, FolderFilter, Message};

pub use max_client::{CachedMessage, ClientCache, ConnectionState, SendStatus};

const NOTICE_TTL: Duration = Duration::from_secs(5);

/// Thin TUI state wrapper around `max_client::ClientCache` + transient status notices.
#[derive(Debug)]
pub struct AppState {
    pub host: String,
    pub connection: ConnectionState,
    pub cache: Arc<RwLock<ClientCache>>,
    pub status_notice: Option<(String, Instant)>,
}

impl AppState {
    pub fn new(host: String, cache: Arc<RwLock<ClientCache>>, connection: ConnectionState) -> Self {
        Self {
            host,
            connection,
            cache,
            status_notice: None,
        }
    }

    pub fn set_notice(&mut self, text: impl Into<String>, now: Instant) {
        self.status_notice = Some((text.into(), now + NOTICE_TTL));
    }

    pub fn prune_expired(&mut self, now: Instant) {
        self.cache.write().unwrap().prune_expired(now);
        if let Some((_, expires)) = &self.status_notice {
            if *expires <= now {
                self.status_notice = None;
            }
        }
    }
}

/// Ordered folders respecting `cache.folders_order` when available.
pub fn ordered_folders(cache: &ClientCache) -> Vec<Folder> {
    if cache.folders.is_empty() {
        return Vec::new();
    }
    if cache.folders_order.is_empty() {
        return cache.folders.clone();
    }
    let mut out = Vec::with_capacity(cache.folders.len());
    for id in &cache.folders_order {
        if let Some(f) = cache.folders.iter().find(|f| &f.id == id) {
            out.push(f.clone());
        }
    }
    for f in &cache.folders {
        if !out.iter().any(|existing| existing.id == f.id) {
            out.push(f.clone());
        }
    }
    out
}

/// Check whether a chat belongs to the given MAX folder.
pub fn chat_matches_folder(cache: &ClientCache, chat: &Chat, folder: &Folder) -> bool {
    if folder.exclude.contains(&chat.id) {
        return false;
    }
    if folder.include.contains(&chat.id) {
        return true;
    }
    let filters = folder.parsed_filters();
    if filters.is_empty() {
        return false;
    }
    filters.iter().any(|filter| match filter {
        FolderFilter::Unread => chat.new_messages > 0,
        FolderFilter::Read => chat.new_messages == 0,
        FolderFilter::Channel => chat.chat_type.eq_ignore_ascii_case("CHANNEL"),
        FolderFilter::Chat => chat.chat_type.eq_ignore_ascii_case("CHAT"),
        FolderFilter::Dialog => chat.chat_type.eq_ignore_ascii_case("DIALOG"),
        FolderFilter::Owner => cache.my_id != 0 && chat.owner == Some(cache.my_id),
        FolderFilter::Mention => chat.last_mention_message_id > 0,
        FolderFilter::Contact => {
            chat.chat_type.eq_ignore_ascii_case("DIALOG")
                && chat
                    .participants
                    .keys()
                    .find(|&&uid| uid != cache.my_id)
                    .and_then(|uid| cache.contacts.get(uid))
                    .is_some()
        }
        FolderFilter::NotContact => {
            chat.chat_type.eq_ignore_ascii_case("DIALOG")
                && chat
                    .participants
                    .keys()
                    .find(|&&uid| uid != cache.my_id)
                    .and_then(|uid| cache.contacts.get(uid))
                    .is_none()
        }
        FolderFilter::Bot => {
            chat.chat_type.eq_ignore_ascii_case("DIALOG")
                && chat
                    .participants
                    .keys()
                    .find(|&&uid| uid != cache.my_id)
                    .and_then(|uid| cache.contacts.get(uid))
                    .map(|c| {
                        c.options
                            .iter()
                            .any(|o| o.eq_ignore_ascii_case("BOT") || o.eq_ignore_ascii_case("OFFICIAL"))
                    })
                    .unwrap_or(false)
        }
        _ => false,
    })
}

/// Filter sorted chat IDs by text query and an optional active folder ID.
pub fn filtered_chat_ids(cache: &ClientCache, search: &str, folder_id: Option<&str>) -> Vec<i64> {
    let base = cache.sorted_chat_ids(search);
    let Some(fid) = folder_id else {
        return base;
    };
    let Some(folder) = cache.folders.iter().find(|f| f.id == fid) else {
        return base;
    };
    base.into_iter()
        .filter(|id| {
            cache
                .chats
                .get(id)
                .map(|chat| chat_matches_folder(cache, chat, folder))
                .unwrap_or(false)
        })
        .collect()
}

/// Sum of unread messages across all cached chats.
pub fn total_unread_count(cache: &ClientCache) -> i64 {
    cache
        .chats
        .values()
        .map(|c| i64::from(c.new_messages.max(0)))
        .sum()
}

/// Extract the best transcribable media ID (`audioId`, `videoId`, or `fileId`) from a message.
pub fn transcribable_media_id(msg: &Message) -> Option<i64> {
    msg.attaches.iter().find_map(|a| {
        let kind = a.attach_type.to_ascii_uppercase();
        if kind == "AUDIO" || kind == "VOICE" || kind == "VIDEO" || kind == "VIDEO_NOTE" {
            a.audio_id.or(a.video_id).or(a.file_id).filter(|&id| id != 0)
        } else {
            a.audio_id.filter(|&id| id != 0)
        }
    })
}

/// Resolve a `ChatIdRef` from cached `Chat` metadata for multi-pin RPCs (`240`/`242`).
pub fn chat_id_ref_for(cache: &ClientCache, chat_id: i64) -> ChatIdRef {
    match cache.chats.get(&chat_id).map(|c| c.chat_type.as_str()) {
        Some("CHANNEL") => ChatIdRef::channel(chat_id),
        Some("CHAT") => ChatIdRef::chat(chat_id),
        _ => ChatIdRef::dialog(chat_id),
    }
}

/// Display text for a cached message, preferring decrypted E2EE text when present.
pub fn message_display_text(cm: &CachedMessage) -> &str {
    cm.decrypted_text
        .as_deref()
        .unwrap_or(cm.msg.text.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use max_proto::payload::{Chat, Contact, ContactName, LoginResponse, Message, MsgSendResponse, Profile};
    use std::collections::BTreeMap;

    #[test]
    fn chats_sort_newest_first_and_filter_cyrillic() {
        let mut cache = ClientCache::new();
        let resp = LoginResponse {
            profile: Some(Profile {
                contact: Contact {
                    id: 10,
                    names: vec![ContactName {
                        first_name: Some("Степан".into()),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                ..Default::default()
            }),
            contacts: vec![Contact {
                id: 20,
                names: vec![ContactName {
                    first_name: Some("Алексей".into()),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            chats: vec![
                Chat {
                    id: 1,
                    chat_type: "CHAT".into(),
                    title: Some("Старый чат".into()),
                    last_event_time: 1000,
                    ..Default::default()
                },
                Chat {
                    id: 2,
                    chat_type: "DIALOG".into(),
                    participants: BTreeMap::from([(10, 0), (20, 0)]),
                    last_event_time: 3000,
                    ..Default::default()
                },
                Chat {
                    id: 0,
                    chat_type: "DIALOG".into(),
                    last_event_time: 2000,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        cache.apply_login(&resp);
        assert!(cache.drain_unknown_contact_batches().is_empty());
        assert_eq!(cache.sorted_chat_ids(""), vec![2, 0, 1]);
        assert_eq!(cache.chat_title(2), "Алексей");
        assert_eq!(cache.chat_title(0), "Избранное");

        assert_eq!(cache.sorted_chat_ids("алекс"), vec![2]);
        assert_eq!(cache.sorted_chat_ids("ИЗБР"), vec![0]);
    }

    #[test]
    fn optimistic_message_reconciles_by_cid_on_msg_send_response() {
        let mut cache = ClientCache::new();
        cache.my_id = 10;
        cache.chats.insert(
            500,
            Chat {
                id: 500,
                chat_type: "DIALOG".into(),
                participants: BTreeMap::from([(10, 100), (20, 200)]),
                ..Default::default()
            },
        );

        let cid = cache.next_cid(5000);
        cache.add_optimistic_message(500, cid, "Тест!".into(), 5000, None);
        assert_eq!(cache.messages[&500].len(), 1);
        assert_eq!(cache.messages[&500][0].status, SendStatus::Pending);
        assert_eq!(cache.messages[&500][0].msg.id, 0);

        let resp = MsgSendResponse {
            chat_id: 500,
            message: Some(Message {
                id: 99999,
                time: 5050,
                sender: 10,
                cid: Some(cid),
                text: "Тест!".into(),
                ..Default::default()
            }),
            chat: None,
            unread: 0,
            mark: 5050,
        };
        cache.apply_message_sent(500, resp.chat_id, cid, resp.chat, resp.message, resp.mark);

        assert_eq!(cache.messages[&500].len(), 1);
        assert_eq!(cache.messages[&500][0].status, SendStatus::Sent);
        assert_eq!(cache.messages[&500][0].msg.id, 99999);
    }

    #[test]
    fn unknown_contacts_are_batched_into_chunks_of_50() {
        let mut cache = ClientCache::new();
        let chats = (1..=65)
            .map(|i| Chat {
                id: i * 10,
                chat_type: "DIALOG".into(),
                participants: BTreeMap::from([(1000, 0), (i, 0)]),
                ..Default::default()
            })
            .collect();
        let resp = LoginResponse {
            profile: Some(Profile {
                contact: Contact {
                    id: 1000,
                    ..Default::default()
                },
                ..Default::default()
            }),
            chats,
            ..Default::default()
        };

        cache.apply_login(&resp);
        let batches = cache.drain_unknown_contact_batches();
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].len(), 50);
        assert_eq!(batches[1].len(), 15);
    }

    #[test]
    fn infers_my_id_from_saved_messages_when_login_omits_profile() {
        let mut cache = ClientCache::new();
        let resp = LoginResponse {
            profile: None,
            chats: vec![
                Chat {
                    id: 0,
                    chat_type: "DIALOG".into(),
                    owner: Some(100),
                    participants: BTreeMap::from([(100, 1000)]),
                    ..Default::default()
                },
                Chat {
                    id: 50,
                    chat_type: "DIALOG".into(),
                    participants: BTreeMap::from([(100, 1000), (200, 2000)]),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        cache.apply_login(&resp);
        assert_eq!(cache.my_id, 100);
        let batches = cache.drain_unknown_contact_batches();
        assert_eq!(batches.len(), 1);
        assert!(batches[0].contains(&100));
        assert!(batches[0].contains(&200));

        cache.apply_contacts(vec![
            Contact {
                id: 100,
                names: vec![ContactName {
                    first_name: Some("Я".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Contact {
                id: 200,
                names: vec![ContactName {
                    first_name: Some("Друг".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ]);
        assert_eq!(cache.my_name, "Я");
        assert_eq!(cache.chat_title(50), "Друг");
        assert_eq!(cache.chat_title(0), "Избранное");
    }

    #[test]
    fn folder_filtering_unread_total_and_media_helpers() {
        use max_proto::payload::MessageAttach;

        let mut cache = ClientCache::new();
        cache.my_id = 1;
        cache.chats.insert(
            10,
            Chat {
                id: 10,
                chat_type: "CHANNEL".into(),
                title: Some("Новости".into()),
                new_messages: 3,
                last_event_time: 5000,
                ..Default::default()
            },
        );
        cache.chats.insert(
            20,
            Chat {
                id: 20,
                chat_type: "DIALOG".into(),
                title: Some("Бот".into()),
                new_messages: 0,
                last_event_time: 4000,
                ..Default::default()
            },
        );
        cache.chats.insert(
            30,
            Chat {
                id: 30,
                chat_type: "CHAT".into(),
                title: Some("Команда".into()),
                new_messages: 2,
                last_event_time: 3000,
                ..Default::default()
            },
        );
        cache.folders = vec![
            Folder {
                id: "unread".into(),
                title: "Новые".into(),
                filters: vec![FolderFilter::Unread.as_i32()],
                exclude: vec![30],
                ..Default::default()
            },
            Folder {
                id: "work".into(),
                title: "Работа".into(),
                include: vec![30],
                ..Default::default()
            },
        ];
        cache.folders_order = vec!["work".into(), "unread".into()];

        assert_eq!(total_unread_count(&cache), 5);
        assert_eq!(
            ordered_folders(&cache)
                .iter()
                .map(|f| f.id.as_str())
                .collect::<Vec<_>>(),
            vec!["work", "unread"]
        );
        assert_eq!(filtered_chat_ids(&cache, "", Some("unread")), vec![10]);
        assert_eq!(filtered_chat_ids(&cache, "", Some("work")), vec![30]);
        assert_eq!(chat_id_ref_for(&cache, 10), ChatIdRef::channel(10));
        assert_eq!(chat_id_ref_for(&cache, 20), ChatIdRef::dialog(20));
        assert_eq!(chat_id_ref_for(&cache, 30), ChatIdRef::chat(30));

        let voice = Message {
            id: 77,
            attaches: vec![MessageAttach {
                attach_type: "AUDIO".into(),
                audio_id: Some(9001),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(transcribable_media_id(&voice), Some(9001));

        let mut cm = CachedMessage::sent(Message {
            text: "cipher".into(),
            ..Default::default()
        });
        assert_eq!(message_display_text(&cm), "cipher");
        cm.decrypted_text = Some("plaintext".into());
        assert_eq!(message_display_text(&cm), "plaintext");
    }
}
