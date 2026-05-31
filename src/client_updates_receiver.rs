use std::{
    collections::{HashMap, VecDeque},
    sync::LazyLock,
    time::Duration,
};

use grammers_client::{Client, InvocationError, client::UpdatesConfiguration};
use grammers_session::types::{PeerId, PeerRef};

use grammers_client::update::Update;
use grammers_tl_types::{self as tl, enums::InputPeer, types::UpdateTranscribedAudio};
use tokio::sync::{Mutex, oneshot};

use crate::{
    DocumentData,
    utils::{
        current_timestamp_millis_u64, get_stop_receiver, gracefully_stop_utils::ReceiverMethods,
    },
    voice_or_video_note_document_id,
};

pub async fn stream_transcription_updates(
    user: Client,
    updates: tokio::sync::mpsc::UnboundedReceiver<grammers_session::updates::UpdatesLike>,
) {
    let mut stop_receiver = get_stop_receiver();
    let mut stream = user
        .stream_updates(
            updates,
            UpdatesConfiguration {
                catch_up: false,
                ..Default::default()
            },
        )
        .await;

    loop {
        let Some(update) = stop_receiver.await_or_catch_stop(stream.next()).await else {
            break;
        };
        let update = match update {
            Ok(update) => update,
            Err(error) => {
                if matches!(error, InvocationError::Dropped) {
                    return;
                }
                eprintln!("user update stream failed: {error}");
                continue;
            }
        };

        if let tl::enums::Update::TranscribedAudio(raw) = update.raw() {
            on_transcribed_audio(raw).await;
            continue;
        }

        let Update::NewMessage(message) = update else {
            continue;
        };

        let Some(document_id) = voice_or_video_note_document_id(&message) else {
            continue;
        };
        let Some(sender_id) = message.sender_id() else {
            continue;
        };

        on_received_voice_or_video_note(
            sender_id,
            document_id,
            message.id(),
            message.peer_ref().await,
        )
        .await
    }
}

type MessageId = i32;

type TranscriptionResult = String;

static TRANSCRIPTION_WAITERS: LazyLock<
    Mutex<HashMap<MessageId, oneshot::Sender<TranscriptionResult>>>,
> = LazyLock::new(|| Mutex::new(HashMap::new()));

async fn on_transcribed_audio(transcribed_audio: &UpdateTranscribedAudio) {
    if transcribed_audio.pending {
        return;
    }
    let mut map = TRANSCRIPTION_WAITERS.lock().await;
    if let Some(oneshot) = map.remove(&transcribed_audio.msg_id) {
        if let Err(_) = oneshot.send(transcribed_audio.text.to_owned()) {
            eprintln!("Failed to send received transcription oneshot");
        };
    }
}

pub async fn set_up_waiter_for_transcribed_audio(message_id: i32) -> oneshot::Receiver<String> {
    let (sender, receiver) = oneshot::channel::<String>();

    {
        let mut guard = TRANSCRIPTION_WAITERS.lock().await;
        guard.insert(message_id, sender);
    }

    receiver
}

pub async fn wait_for_transcribed_audio(
    message_id: i32,
    receiver: &mut oneshot::Receiver<String>,
    timeout: Duration,
) -> Option<String> {
    let Ok(result) = tokio::time::timeout(timeout, receiver).await else {
        eprintln!("timed out waiting for voice/video note");
        {
            let mut guard = TRANSCRIPTION_WAITERS.lock().await;
            guard.remove(&message_id);
        }
        return None;
    };

    match result {
        Ok(result) => Some(result),
        Err(error) => {
            eprintln!("voice/video note waiter was dropped: {error}");
            None
        }
    }
}

type WaitKey = (PeerId, i64);

type VoiceEvent = (i32, InputPeer, DocumentData);

static VOICE_WAITERS: LazyLock<
    Mutex<(
        HashMap<WaitKey, Vec<oneshot::Sender<VoiceEvent>>>,
        VecDeque<(WaitKey, VoiceEvent, u64)>,
    )>,
> = LazyLock::new(|| Mutex::new((HashMap::new(), VecDeque::new())));

async fn on_received_voice_or_video_note(
    sender_id: PeerId,
    document_data: DocumentData,
    message_id: i32,
    input_peer: Option<PeerRef>,
) {
    let Some(input_peer) = input_peer else {
        eprintln!("peer is not in cache at on_received_voice_or_video_note");
        return;
    };

    let key = (sender_id, document_data.document_id);
    let value = (message_id, input_peer.into(), document_data);
    let current_timestamp = current_timestamp_millis_u64();

    let mut guard = VOICE_WAITERS.lock().await;

    if let Some(oneshots) = guard.0.remove(&key) {
        for oneshot in oneshots {
            if let Err(_) = oneshot.send(value.clone()) {
                eprintln!("Failed to send received voice or video note oneshot");
            };
        }
    }
    guard.1.push_back((key, value, current_timestamp));
    loop {
        if guard
            .1
            .pop_front_if(|first_element| (current_timestamp - first_element.2) > 5_000)
            .is_none()
        {
            break;
        }
    }
}

pub async fn set_up_waiter_for_voice_or_video_note(
    sender_id: PeerId,
    document_id: i64,
    old_document_id: Option<i64>,
) -> oneshot::Receiver<VoiceEvent> {
    let (sender, receiver) = oneshot::channel::<VoiceEvent>();

    {
        let mut guard = VOICE_WAITERS.lock().await;
        guard
            .0
            .entry((sender_id, document_id))
            .or_default()
            .push(sender);
        if let Some(old_document_id) = old_document_id {
            guard.0.remove(&(sender_id, old_document_id));
        }
    }

    receiver
}

pub async fn wait_for_voice_or_video_note(
    sender_id: PeerId,
    document_id: i64,
    timeout: Duration,
    receiver: oneshot::Receiver<VoiceEvent>,
) -> Option<VoiceEvent> {
    {
        let guard = VOICE_WAITERS.lock().await;
        for element in guard.1.iter() {
            if element.0 == (sender_id, document_id) {
                return Some(element.1.clone());
            }
        }
    }

    let Ok(result) = tokio::time::timeout(timeout, receiver).await else {
        eprintln!("timed out waiting for voice/video note");
        {
            let mut guard = VOICE_WAITERS.lock().await;
            guard.0.remove(&(sender_id, document_id));
        }
        return None;
    };

    match result {
        Ok(result) => Some(result),
        Err(error) => {
            eprintln!("voice/video note waiter was dropped: {error}");
            None
        }
    }
}
