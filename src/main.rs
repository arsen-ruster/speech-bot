use grammers_client::media::{Document, Media};
use grammers_client::message::Message;
use grammers_tl_types as tl;
use grammers_tl_types::enums::DocumentAttribute;
use grammers_tl_types::types::{DocumentAttributeAudio, DocumentAttributeVideo};

use crate::client_updates_receiver::stream_transcription_updates;
use crate::env_config::CONFIG;
use crate::log_in::{connect_client, sign_in_bot, sign_in_user};
use crate::utils::{ClientMethods, SenderMethods, await_shutdown_signal, init_and_get_sender};

pub mod client_updates_receiver;
pub mod dotenv;
pub mod env_config;
pub mod handle_bot_updates;
pub mod log_in;
pub mod resolve_user_peer;
pub mod transcript_map;
pub mod utils;

const GREETING_TEXT: &str = "\
Я расшифровываю текст из голосовых сообщений и кружков бесплатно, без рекламы, и при этом даже не сливаю ваши данные в российский государственный финтех.\n\n\
Полученные голосовые я пересылаю на аккаунт с Telegram Premium и расшифровываю через сервер Telegram, после чего удаляю у себя.\n\n\
По вопросам сотрудничества: @rust4ever";
const START_PROCESSING_TEXT: &str = "Расшифровываю...";

#[tokio::main]
async fn main() {
    let (user, user_handle, user_updates, user_runner) =
        connect_client(&CONFIG.user_session, &CONFIG.user_api).await;

    let user_me = sign_in_user(&user).await;

    let user_me = match user_me {
        Some(user) => user,
        None => user.get_me_unchecked().await,
    };

    let stop_sender = init_and_get_sender();
    tokio::spawn(stream_transcription_updates(user.clone(), user_updates));

    let mut bot_handles = Vec::new();
    let mut bot_runners = Vec::new();
    let mut bot_updates_stream_handlers = Vec::new();

    for bot_config in &CONFIG.bots {
        let (bot, bot_handle, bot_updates, bot_runner) =
            connect_client(&bot_config.session, &CONFIG.bot_api).await;

        let bot_me = sign_in_bot(&bot, &bot_config.token).await;
        let bot_me = match bot_me {
            Some(user) => user,
            None => bot.get_me_unchecked().await,
        };

        let premium_user_peer =
            resolve_user_peer::resolve_premium_user_peer(&bot, &user, &bot_me, &user_me).await;
        let bot_id = bot_me.id();
        let bot_username = bot_me.username().unwrap_or("<no username>").to_string();

        let bot_updates_stream_handler = tokio::spawn(handle_bot_updates::handle_bot_stream(
            bot,
            user.clone(),
            bot_updates,
            premium_user_peer,
            bot_id,
        ));

        eprintln!("Bot @{bot_username} is running");

        bot_handles.push(bot_handle);
        bot_runners.push(bot_runner);
        bot_updates_stream_handlers.push((bot_username, bot_updates_stream_handler));
    }

    await_shutdown_signal().await;

    eprintln!("Shutting down...");
    stop_sender.send_stop_signal();

    for bot_handle in bot_handles {
        bot_handle.quit();
    }
    user_handle.quit();

    for bot_runner in bot_runners {
        let _ = bot_runner.await;
    }
    let _ = user_runner.await;

    for (bot_username, bot_updates_stream_handler) in bot_updates_stream_handlers {
        if let Err(error) = bot_updates_stream_handler.await {
            eprintln!("Failed to await bot_updates_stream_handler for @{bot_username}: {error}");
        };
    }
}

#[allow(dead_code)]
#[derive(Clone)]
pub struct DocumentData {
    document_id: i64,
    dc_id: i32,
    input_media: tl::types::InputMediaDocument,
    source_document: Document,
    size: usize,
    name: String,
    mime_type: String,
    attributes: Vec<tl::enums::DocumentAttribute>,
    force_reupload: bool,
}

fn voice_or_video_note_document_id(message: &Message) -> Option<DocumentData> {
    let Some(Media::Document(source_document)) = message.media() else {
        return None;
    };

    source_document.raw.document.as_ref().and_then(|document| {
        let tl::enums::Document::Document(document) = document else {
            return None;
        };

        let mut is_supported = false;
        let mut force_reupload = false;
        for attribute in document.attributes.iter() {
            match attribute {
                tl::enums::DocumentAttribute::Audio(audio) => {
                    is_supported = true;
                    if !audio.voice {
                        force_reupload = true
                    }
                    break;
                }
                tl::enums::DocumentAttribute::Video(video) => {
                    if video.round_message {
                        is_supported = true;
                        break;
                    }
                }
                _ => {}
            }
        }

        is_supported.then_some(DocumentData {
            document_id: document.id,
            dc_id: document.dc_id,
            input_media: tl::types::InputMediaDocument {
                spoiler: false,
                id: tl::types::InputDocument {
                    id: document.id,
                    access_hash: document.access_hash,
                    file_reference: document.file_reference.clone(),
                }
                .into(),
                video_cover: None,
                video_timestamp: None,
                ttl_seconds: None,
                query: None,
            },
            source_document: source_document.clone(),
            size: document.size as usize,
            name: document
                .attributes
                .iter()
                .find_map(|attr| match attr {
                    tl::enums::DocumentAttribute::Filename(filename) => {
                        Some(filename.file_name.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| "voice.ogg".to_string()),
            mime_type: document.mime_type.clone(),
            attributes: modify_attributes(&document.attributes),
            force_reupload,
        })
    })
}

fn modify_attributes(attributes: &[DocumentAttribute]) -> Vec<DocumentAttribute> {
    attributes
        .iter()
        .map(|attribute| match attribute {
            tl::enums::DocumentAttribute::Audio(audio) => {
                DocumentAttribute::Audio(DocumentAttributeAudio {
                    voice: true,
                    duration: audio.duration,
                    title: None,
                    performer: None,
                    waveform: audio.waveform.clone(),
                })
            }
            tl::enums::DocumentAttribute::Video(video) => {
                DocumentAttribute::Video(DocumentAttributeVideo {
                    round_message: true,
                    supports_streaming: false,
                    nosound: false,
                    duration: video.duration,
                    w: video.w,
                    h: video.h,
                    preload_prefix_size: video.preload_prefix_size,
                    video_start_ts: video.video_start_ts,
                    video_codec: video.video_codec.clone(),
                })
            }
            other => other.to_owned(),
        })
        .collect()
}
