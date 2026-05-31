use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use grammers_client::update::MessageDeletion;
use grammers_session::types::{PeerId, PeerKind, PeerRef};

static TRANSCRIPTS: LazyLock<Mutex<HashMap<OriginalMessageKey, Vec<TranscriptMessage>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum OriginalMessageKey {
    Channel {
        bot_id: PeerId,
        channel_id: i64,
        message_id: i32,
    },
    Global {
        bot_id: PeerId,
        message_id: i32,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct TranscriptMessage {
    pub peer: PeerRef,
    pub message_id: i32,
}

pub fn insert_original(
    bot_id: PeerId,
    original_peer: PeerRef,
    original_message_id: i32,
    transcript_peer: PeerRef,
    transcript_message_id: i32,
) {
    TRANSCRIPTS
        .lock()
        .expect("TRANSCRIPTS lock is poisoned")
        .insert(
            original_message_key(bot_id, original_peer, original_message_id),
            vec![TranscriptMessage {
                peer: transcript_peer,
                message_id: transcript_message_id,
            }],
        );
}

pub fn append_reply(
    bot_id: PeerId,
    original_peer: PeerRef,
    original_message_id: i32,
    reply_peer: PeerRef,
    reply_id: i32,
) {
    let mut map = TRANSCRIPTS.lock().expect("TRANSCRIPTS lock is poisoned");
    map.entry(original_message_key(
        bot_id,
        original_peer,
        original_message_id,
    ))
    .or_default()
    .push(TranscriptMessage {
        peer: reply_peer,
        message_id: reply_id,
    });
}

pub fn remove_for_deletion(bot_id: PeerId, deletion: &MessageDeletion) -> Vec<TranscriptMessage> {
    let keys = deletion
        .messages()
        .iter()
        .copied()
        .map(|message_id| match deletion.channel_id() {
            Some(channel_id) => OriginalMessageKey::Channel {
                bot_id,
                channel_id,
                message_id,
            },
            None => OriginalMessageKey::Global { bot_id, message_id },
        })
        .collect::<Vec<_>>();

    let mut map = TRANSCRIPTS.lock().expect("TRANSCRIPTS lock is poisoned");
    keys.into_iter()
        .filter_map(|key| map.remove(&key))
        .flatten()
        .collect()
}

fn original_message_key(bot_id: PeerId, peer: PeerRef, message_id: i32) -> OriginalMessageKey {
    if peer.id.kind() == PeerKind::Channel {
        OriginalMessageKey::Channel {
            bot_id,
            channel_id: peer.id.bare_id_unchecked(),
            message_id,
        }
    } else {
        OriginalMessageKey::Global { bot_id, message_id }
    }
}
