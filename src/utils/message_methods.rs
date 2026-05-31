use grammers_client::update::Message;
use grammers_session::types::PeerKind;
use grammers_tl_types as tl;

const TELEGRAM_MESSAGE_LIMIT: usize = 4096;

#[allow(async_fn_in_trait)]
pub trait MessageMethods {
    fn is_private(&self) -> bool;
}

impl MessageMethods for Message {
    fn is_private(&self) -> bool {
        matches!(self.peer_id().kind(), PeerKind::User)
    }
}

pub fn make_quoted_message(text: &str) -> grammers_client::message::InputMessage {
    let text = text.trim();
    let length = text.encode_utf16().count().min(i32::MAX as usize) as i32;

    grammers_client::message::InputMessage::new()
        .text(text.to_string())
        .fmt_entities([tl::types::MessageEntityBlockquote {
            collapsed: true,
            offset: 0,
            length,
        }
        .into()])
}

pub fn make_simple_message(text: &str) -> grammers_client::message::InputMessage {
    grammers_client::message::InputMessage::new().text(text.trim().to_string())
}

pub fn split_telegram_message(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;

    for word in text.split_inclusive(char::is_whitespace) {
        let word_len = word.encode_utf16().count();
        if current_len + word_len > TELEGRAM_MESSAGE_LIMIT && !current.is_empty() {
            chunks.push(current);
            current = String::new();
            current_len = 0;
        }

        if word_len <= TELEGRAM_MESSAGE_LIMIT {
            current.push_str(word);
            current_len += word_len;
            continue;
        }

        for ch in word.chars() {
            let ch_len = ch.len_utf16();
            if current_len + ch_len > TELEGRAM_MESSAGE_LIMIT && !current.is_empty() {
                chunks.push(current);
                current = String::new();
                current_len = 0;
            }

            current.push(ch);
            current_len += ch_len;
        }
    }

    if !current.is_empty() {
        chunks.push(current);
    }

    chunks
}
