use grammers_client::InvocationError;
use grammers_client::update::Update;
use grammers_client::{Client, client::UpdatesConfiguration};
use grammers_session::types::{PeerId, PeerRef};

use tokio::task::JoinSet;

use crate::utils::JoinSetMethods;
use crate::utils::get_stop_receiver;
use crate::utils::gracefully_stop_utils::ReceiverMethods;

pub mod handle_deleted_message;
pub mod handle_incoming_message;

pub async fn handle_bot_stream(
    bot: Client,
    user: Client,
    bot_updates: tokio::sync::mpsc::UnboundedReceiver<grammers_session::updates::UpdatesLike>,
    premium_user_peer: PeerRef,
    bot_id: PeerId,
) {
    let mut stop_receiver = get_stop_receiver();
    let mut bot_stream = bot
        .stream_updates(
            bot_updates,
            UpdatesConfiguration {
                catch_up: true,
                ..Default::default()
            },
        )
        .await;
    let mut handlers = JoinSet::new();

    loop {
        handlers.clean_finished();

        let Some(update) = stop_receiver.await_or_catch_stop(bot_stream.next()).await else {
            break;
        };

        let update = match update {
            Ok(update) => update,
            Err(error) => {
                if matches!(error, InvocationError::Dropped) {
                    return;
                }
                eprintln!("bot update stream failed: {error}");
                continue;
            }
        };

        if let Update::MessageDeleted(deletion) = update {
            handlers.spawn(handle_deleted_message::handle_deleted_messages(
                bot.clone(),
                bot_id,
                deletion,
            ));
            bot_stream.sync_update_state().await;
            continue;
        }

        let Update::NewMessage(message) = update else {
            continue;
        };

        if message.outgoing() {
            continue;
        }

        bot_stream.sync_update_state().await;

        handlers.spawn(handle_incoming_message::handle_bot_incoming_message(
            bot.clone(),
            user.clone(),
            message,
            premium_user_peer,
            bot_id,
        ));
    }
    while handlers.join_next().await.is_some() {}
}
