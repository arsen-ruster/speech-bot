use grammers_client::Client;
use grammers_client::InvocationError;
use grammers_client::message::Message as SentMessage;

use grammers_session::types::PeerRef;

use grammers_tl_types as tl;
use tokio::io::AsyncWriteExt;

use crate::DocumentData;

use crate::utils::error_handling::handle_flood_error;

pub async fn send_media_to_premium_user(
    bot: &Client,
    premium_user_peer: PeerRef,
    document_data: &DocumentData,
) -> Result<SentMessage, String> {
    if !document_data.force_reupload {
        let cached_media_message =
            grammers_client::message::InputMessage::new().media(document_data.input_media.clone());

        match handle_flood_error(
            "send voice message to premium user",
            async || {
                bot.send_message(premium_user_peer, cached_media_message.clone())
                    .await
            },
            5,
        )
        .await
        {
            Ok(message) => return Ok(message),
            Err(error) if is_copy_restricted_error(&error) => {
                eprintln!("cached media send is restricted, downloading and re-uploading media");
            }
            Err(error) => {
                return Err(format!("Failed to send media to premium user: {error}"));
            }
        }
    }

    let uploaded = upload_document_streaming(bot, document_data)
        .await
        .map_err(|error| format!("Failed to re-upload protected media: {error}"))?;

    let uploaded_media =
        grammers_client::message::InputMessage::new()
            .media(tl::types::InputMediaUploadedDocument {
            nosound_video: document_data.attributes.iter().any(
                |attr| matches!(attr, tl::enums::DocumentAttribute::Video(video) if video.nosound),
            ),
            force_file: false,
            spoiler: false,
            file: uploaded.raw,
            thumb: None,
            mime_type: document_data.mime_type.clone(),
            attributes: document_data.attributes.clone(),
            stickers: None,
            video_cover: None,
            video_timestamp: None,
            ttl_seconds: None,
        });

    handle_flood_error(
        "send voice message to premium user with reupload",
        async || {
            bot.send_message(premium_user_peer, uploaded_media.clone())
                .await
        },
        5,
    )
    .await
    .map_err(|error| format!("Failed to send re-uploaded media to premium user: {error}"))
}

async fn upload_document_streaming(
    bot: &Client,
    document_data: &DocumentData,
) -> Result<grammers_client::media::Uploaded, std::io::Error> {
    let (mut reader, mut writer) = tokio::io::duplex(512 * 1024);
    let client = bot.clone();
    let source_document = document_data.source_document.clone();

    let download_task = tokio::spawn(async move {
        let mut download = client.iter_download(&source_document);
        while let Some(chunk) = download.next().await.map_err(std::io::Error::other)? {
            writer.write_all(&chunk).await?;
        }

        Ok::<(), std::io::Error>(())
    });

    let upload_result = bot
        .upload_stream(&mut reader, document_data.size, document_data.name.clone())
        .await;

    if upload_result.is_err() {
        drop(reader);
    }

    download_task.await.map_err(std::io::Error::other)??;

    upload_result
}

fn is_copy_restricted_error(error: &InvocationError) -> bool {
    matches!(
        error,
        InvocationError::Rpc(rpc_error)
            if rpc_error.is("CHAT_FORWARDS_RESTRICTED")
                || rpc_error.is("FORWARDS_RESTRICTED")
                || rpc_error.name.contains("FORWARDS_RESTRICTED")
    )
}
