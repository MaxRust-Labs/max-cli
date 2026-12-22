use std::path::PathBuf;

/// Parsed slash command typed inside the TUI composer (`/` prefix).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlashCommand {
    Help,
    Info,
    Read,
    LoadChats,
    Search(String),
    SendPhoto { path: PathBuf, caption: Option<String> },
    SendFile { path: PathBuf, caption: Option<String> },
    SendVoice { path: PathBuf, encode: bool },
    SendCircle { path: PathBuf, encode: bool },
    Forward { chat_id: i64, message_id: i64, comment: Option<String> },
    Pin,
    Unpin,
    UnpinAll,
    Transcribe,
    Stats,
    StopLocation,
    Retry,
    Typing(Option<bool>),
    Leave,
    Hide,
    Clear { for_all: bool },
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseSlashResult {
    NotCommand,
    Command(SlashCommand),
    Error(String),
}

/// Split arguments respecting simple double quotes (useful for Windows paths with spaces).
fn split_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
            }
            '\\' if in_quotes => {
                if let Some(&next) = chars.peek() {
                    if next == '"' || next == '\\' {
                        current.push(chars.next().unwrap());
                    } else {
                        current.push(ch);
                    }
                } else {
                    current.push(ch);
                }
            }
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

fn split_path_and_caption(rest: &str) -> Result<(PathBuf, Option<String>), String> {
    let args = split_args(rest);
    if args.is_empty() {
        return Err("укажите путь к файлу".into());
    }
    let path = PathBuf::from(&args[0]);
    let caption = if args.len() > 1 {
        Some(args[1..].join(" "))
    } else {
        None
    };
    Ok((path, caption))
}

/// Parse a message draft if it starts with a slash command (`/`).
/// Messages starting with `//` are treated as literal text after stripping one slash? No —
/// unknown commands return an error so typos aren't accidentally sent to a chat!
pub fn parse_slash_command(raw: &str) -> ParseSlashResult {
    let trimmed = raw.trim();
    if !trimmed.starts_with('/') || trimmed.starts_with("//") {
        return ParseSlashResult::NotCommand;
    }

    let (cmd, rest) = match trimmed.split_once(char::is_whitespace) {
        Some((c, r)) => (c, r.trim()),
        None => (trimmed, ""),
    };

    match cmd.to_ascii_lowercase().as_str() {
        "/help" | "/h" | "/?" => ParseSlashResult::Command(SlashCommand::Help),
        "/info" | "/chat" => ParseSlashResult::Command(SlashCommand::Info),
        "/read" => ParseSlashResult::Command(SlashCommand::Read),
        "/loadchats" | "/chats" => ParseSlashResult::Command(SlashCommand::LoadChats),
        "/search" | "/find" => {
            if rest.is_empty() {
                ParseSlashResult::Error("Использование: /search <запрос>".into())
            } else {
                ParseSlashResult::Command(SlashCommand::Search(rest.to_owned()))
            }
        }
        "/photo" => match split_path_and_caption(rest) {
            Ok((path, caption)) => {
                ParseSlashResult::Command(SlashCommand::SendPhoto { path, caption })
            }
            Err(_) => ParseSlashResult::Error("Использование: /photo <путь> [подпись]".into()),
        },
        "/file" => match split_path_and_caption(rest) {
            Ok((path, caption)) => {
                ParseSlashResult::Command(SlashCommand::SendFile { path, caption })
            }
            Err(_) => ParseSlashResult::Error("Использование: /file <путь> [подпись]".into()),
        },
        "/voice" => {
            let args = split_args(rest);
            let encode = args.iter().any(|a| a == "--encode");
            let path = args.into_iter().find(|a| a != "--encode");
            match path {
                Some(p) => ParseSlashResult::Command(SlashCommand::SendVoice {
                    path: PathBuf::from(p),
                    encode,
                }),
                None => ParseSlashResult::Error("Использование: /voice <путь> [--encode]".into()),
            }
        }
        "/circle" => {
            let args = split_args(rest);
            let encode = args.iter().any(|a| a == "--encode");
            let path = args.into_iter().find(|a| a != "--encode");
            match path {
                Some(p) => ParseSlashResult::Command(SlashCommand::SendCircle {
                    path: PathBuf::from(p),
                    encode,
                }),
                None => ParseSlashResult::Error("Использование: /circle <путь> [--encode]".into()),
            }
        }
        "/forward" | "/fwd" => {
            let args = split_args(rest);
            if args.len() < 2 {
                return ParseSlashResult::Error(
                    "Использование: /forward <chat_id> <msg_id> [текст]".into(),
                );
            }
            let Ok(chat_id) = args[0].parse::<i64>() else {
                return ParseSlashResult::Error("Неверный chat_id для /forward".into());
            };
            let Ok(message_id) = args[1].parse::<i64>() else {
                return ParseSlashResult::Error("Неверный msg_id для /forward".into());
            };
            let comment = if args.len() > 2 {
                Some(args[2..].join(" "))
            } else {
                None
            };
            ParseSlashResult::Command(SlashCommand::Forward {
                chat_id,
                message_id,
                comment,
            })
        }
        "/pin" => ParseSlashResult::Command(SlashCommand::Pin),
        "/unpin" => ParseSlashResult::Command(SlashCommand::Unpin),
        "/unpin-all" => ParseSlashResult::Command(SlashCommand::UnpinAll),
        "/transcribe" | "/tr" => ParseSlashResult::Command(SlashCommand::Transcribe),
        "/stats" | "/stat" => ParseSlashResult::Command(SlashCommand::Stats),
        "/stop-location" | "/locstop" => ParseSlashResult::Command(SlashCommand::StopLocation),
        "/retry" => ParseSlashResult::Command(SlashCommand::Retry),
        "/typing" => match rest.to_ascii_lowercase().as_str() {
            "" => ParseSlashResult::Command(SlashCommand::Typing(None)),
            "on" | "1" | "true" => ParseSlashResult::Command(SlashCommand::Typing(Some(true))),
            "off" | "0" | "false" => ParseSlashResult::Command(SlashCommand::Typing(Some(false))),
            _ => ParseSlashResult::Error("Использование: /typing [on|off]".into()),
        },
        "/leave" => ParseSlashResult::Command(SlashCommand::Leave),
        "/hide" => ParseSlashResult::Command(SlashCommand::Hide),
        "/clear" => {
            let for_all = rest.eq_ignore_ascii_case("--for-all") || rest.eq_ignore_ascii_case("all");
            ParseSlashResult::Command(SlashCommand::Clear { for_all })
        }
        "/quit" | "/exit" | "/q" => ParseSlashResult::Command(SlashCommand::Quit),
        other => ParseSlashResult::Error(format!(
            "Неизвестная команда {other} (введите /help или //текст для отправки со слэшем)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_escaped_messages_as_non_commands() {
        assert_eq!(parse_slash_command("привет"), ParseSlashResult::NotCommand);
        assert_eq!(parse_slash_command("//notcmd"), ParseSlashResult::NotCommand);
    }

    #[test]
    fn parses_media_with_quoted_windows_path_and_caption() {
        let parsed = parse_slash_command(r#"/photo "C:\My Photos\cat.jpg" Мой кот"#);
        assert_eq!(
            parsed,
            ParseSlashResult::Command(SlashCommand::SendPhoto {
                path: PathBuf::from(r"C:\My Photos\cat.jpg"),
                caption: Some("Мой кот".into()),
            })
        );
    }

    #[test]
    fn parses_forward_typing_and_unknown_command() {
        assert_eq!(
            parse_slash_command("/fwd -100 42 смотри"),
            ParseSlashResult::Command(SlashCommand::Forward {
                chat_id: -100,
                message_id: 42,
                comment: Some("смотри".into()),
            })
        );
        assert_eq!(
            parse_slash_command("/typing off"),
            ParseSlashResult::Command(SlashCommand::Typing(Some(false)))
        );
        assert!(matches!(
            parse_slash_command("/unknown"),
            ParseSlashResult::Error(_)
        ));
    }
}
