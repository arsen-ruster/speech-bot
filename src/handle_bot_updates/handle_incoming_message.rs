use std::time::Duration;

use chrono::Utc;
use chrono_tz::Europe::Moscow;
use grammers_client::Client;
use grammers_client::InvocationError;
use grammers_client::message::Message as SentMessage;
use grammers_client::update::Message;
use grammers_session::types::{PeerId, PeerRef};

use grammers_tl_types as tl;

use crate::DocumentData;
use crate::client_updates_receiver::set_up_waiter_for_transcribed_audio;
use crate::client_updates_receiver::set_up_waiter_for_voice_or_video_note;
use crate::utils::error_handling::handle_flood_error;
use crate::utils::error_handling::handle_flood_error_with_callback;
use crate::utils::error_handling::handle_telegram_server_error;
use crate::utils::forward_voice_or_video_note::send_media_to_premium_user;
use crate::utils::message_methods::MessageMethods;
use crate::utils::message_methods::make_quoted_message;
use crate::utils::message_methods::make_simple_message;
use crate::utils::message_methods::split_telegram_message;

use crate::{
    GREETING_TEXT, START_PROCESSING_TEXT,
    client_updates_receiver::{wait_for_transcribed_audio, wait_for_voice_or_video_note},
    env_config::CONFIG,
    transcript_map, voice_or_video_note_document_id,
};

pub async fn handle_bot_incoming_message(
    bot_client: Client,
    user_client: Client,
    message: Message,
    premium_user_peer: PeerRef,
    bot_id: PeerId,
) {
    let Some(source_peer) = message.peer_ref().await else {
        eprintln!("message peer is missing from session cache at handle_bot_update");
        return;
    };
    let Some(document_id) = voice_or_video_note_document_id(&message) else {
        if message.is_private() {
            if let Err(error) = message.reply(GREETING_TEXT).await {
                eprintln!("Failed to send private reply GREETING_TEXT: {error}")
            };
        }
        return;
    };

    let status_message = match bot_client
        .send_message(
            source_peer,
            grammers_client::message::InputMessage::new()
                .text(START_PROCESSING_TEXT)
                .reply_to(Some(message.id())),
        )
        .await
    {
        Ok(result) => result,
        Err(error) => {
            eprintln!("failed to send processing status message: {error}");
            return;
        }
    };
    transcript_map::insert_original(
        bot_id,
        source_peer,
        message.id(),
        source_peer,
        status_message.id(),
    );

    let result = transcribe_via_premium_user(
        &bot_client,
        &user_client,
        premium_user_peer,
        bot_id,
        document_id,
        async |sleep_seconds: u64| {
            if sleep_seconds < 5 {
                return;
            }
            let available_at = (Utc::now() + Duration::from_secs(sleep_seconds))
                .with_timezone(&Moscow)
                .format("%H:%M");
            if let Err(error) = handle_flood_error(
                "edit status message",
                async || {
                    status_message
                        .edit(format!(
                            "Telegram позволит расшифровать сообщение только в {available_at} МСК"
                        ))
                        .await
                },
                5,
            )
            .await
            {
                eprintln!("failed to edit status message: {error}");
            }
        },
    )
    .await;

    let reply_ids = send_result_text(&bot_client, source_peer, &status_message, result).await;
    for reply_id in reply_ids {
        transcript_map::append_reply(bot_id, source_peer, message.id(), source_peer, reply_id);
    }
}

async fn transcribe_via_premium_user<ErrorCallback, ErrorCallbackFuture>(
    bot: &Client,
    user: &Client,
    premium_user_peer: PeerRef,
    bot_id: PeerId,
    document_data: DocumentData,
    on_flood_error_callback: ErrorCallback,
) -> Result<String, String>
where
    ErrorCallback: FnMut(u64) -> ErrorCallbackFuture + Clone,
    ErrorCallbackFuture: Future<Output = ()>,
{
    let mut waiter =
        set_up_waiter_for_voice_or_video_note(bot_id, document_data.document_id, None).await;
    let sent_media = match send_media_to_premium_user(bot, premium_user_peer, &document_data).await
    {
        Ok(ok) => ok,
        Err(error) => {
            eprintln!("Failed to forward media to premium user: {error}");
            return Err("Internal bot error".to_string());
        }
    };
    let Some(sent_actual_media) = sent_media.media() else {
        eprintln!("sent_media does not have media: {sent_media:?}");
        return Err("Внутренняя ошибка".to_string());
    };
    let Some(tl::enums::InputMedia::Document(sent_document)) =
        sent_actual_media.to_raw_input_media()
    else {
        eprintln!("sent_media does not have document: {sent_media:?}");
        return Err("Внутренняя ошибка".to_string());
    };
    let tl::enums::InputDocument::Document(sent_document) = sent_document.id else {
        eprintln!("sent_media does not have document id: {sent_media:?}");
        return Err("Внутренняя ошибка".to_string());
    };
    if sent_document.id != document_data.document_id {
        waiter = set_up_waiter_for_voice_or_video_note(
            bot_id,
            sent_document.id,
            Some(document_data.document_id),
        )
        .await;
    }

    let sent_media_message_id = sent_media.id();

    let result = async {
        let Some((user_message_id, input_peer, document_data)) = wait_for_voice_or_video_note(
            bot_id,
            document_data.document_id,
            Duration::from_secs(30),
            waiter,
        )
        .await
        else {
            eprintln!("user client не дождался сообщения от бота");
            return Err("Internal bot error".to_string());
        };
        transcribe_message(
            user,
            input_peer,
            user_message_id,
            document_data,
            on_flood_error_callback,
        )
        .await
    }
    .await;

    if result.is_ok() {
        if let Err(error) = bot
            .delete_messages(premium_user_peer, &[sent_media_message_id])
            .await
        {
            eprintln!("Failed to delete sent media from premium user chat: {error}");
        }
    } else {
        eprintln!("Сообщение с ошибкой не удалено");
    }

    result
}

async fn transcribe_message<ErrorCallback, ErrorCallbackFuture>(
    user_client: &Client,
    peer: tl::enums::InputPeer,
    message_id: i32,
    _document_data: DocumentData,
    on_flood_error_callback: ErrorCallback,
) -> Result<String, String>
where
    ErrorCallback: FnMut(u64) -> ErrorCallbackFuture + Clone,
    ErrorCallbackFuture: Future<Output = ()>,
{
    eprintln!("transcribing message id {message_id}");
    let mut receiver = set_up_waiter_for_transcribed_audio(message_id).await;
    let response = tokio::select! {
        response = async {handle_telegram_server_error(
            &format!("TranscribeAudio {message_id}"),
            async || {
                handle_flood_error_with_callback(
                    &format!("TranscribeAudio {message_id}"),
                    async || {
                        user_client
                            .invoke(&tl::functions::messages::TranscribeAudio {
                                peer: peer.clone(),
                                msg_id: message_id,
                            })
                            .await
                    },
                    5,
                    on_flood_error_callback.clone(),
                )
                .await
            },
            200,
            2_000,
            240_000,
            &["INTERDC_CALL_ERROR", "INTERDC_CALL_RICH_ERROR"],
        ).await} => {
            response
        },
        transcribed_audio = &mut receiver => {
            return match transcribed_audio {
                Ok(result) => Ok(result),
                Err(_) => {
                    eprintln!("receiver dropped at transcribe_message");
                    Err("Внутренняя ошибка бота".to_string())
                }
            };
        }
    };

    let response = match response {
        Ok(ok) => ok,
        Err(error) => {
            let tg_error = match &error {
                InvocationError::Rpc(rpc_error) => format!("Telegram error {}", rpc_error.name),
                _ => "Telegram error".to_string(),
            };
            eprintln!("Telegram transcription request failed: {error}");
            return Err(tg_error);
        }
    };

    let tl::enums::messages::TranscribedAudio::Audio(audio) = response;
    if !audio.pending {
        return Ok(audio.text);
    }
    if let Some(text) = wait_for_transcribed_audio(message_id, &mut receiver, CONFIG.timeout).await
    {
        Ok(text)
    } else {
        Err("Не удалось дождаться полной расшифровки текста".to_string())
    }
}

pub async fn send_result_text(
    bot_client: &Client,
    source_peer: PeerRef,
    status_message: &SentMessage,
    result: Result<String, String>,
) -> Vec<i32> {
    let mut sent_message_ids = Vec::new();
    let mut chunks = match result {
        Ok(text) => {
            let chunks = split_telegram_message(text.trim());
            if chunks.is_empty() {
                vec![make_simple_message("Сообщение не содержит текста")]
            } else {
                chunks
                    .into_iter()
                    .map(|chunk| make_quoted_message(&chunk))
                    .collect()
            }
        }
        Err(err) => {
            vec![make_simple_message(&format!(
                "Не удалось расшифровать сообщение: {err}"
            ))]
        }
    };

    let first_chunk = chunks.remove(0);
    if let Err(error) = handle_flood_error(
        "edit status message",
        async || status_message.edit(first_chunk.clone()).await,
        5,
    )
    .await
    {
        eprintln!("failed to edit status message: {error}");
    }

    for chunk in chunks.into_iter() {
        match handle_flood_error(
            "send status chunk message",
            async || {
                bot_client
                    .send_message(
                        source_peer,
                        chunk.clone().reply_to(Some(status_message.id())),
                    )
                    .await
            },
            5,
        )
        .await
        {
            Ok(message) => sent_message_ids.push(message.id()),
            Err(error) => eprintln!("failed to send chunk status message: {error}"),
        }
    }

    sent_message_ids
}
