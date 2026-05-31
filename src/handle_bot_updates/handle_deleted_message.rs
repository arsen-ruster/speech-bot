use crate::transcript_map::remove_for_deletion;
use grammers_client::Client;
use grammers_client::update::MessageDeletion;
use grammers_session::types::PeerId;

pub async fn handle_deleted_messages(bot: Client, bot_id: PeerId, deletion: MessageDeletion) {
    for transcript in remove_for_deletion(bot_id, &deletion) {
        if let Err(error) = bot
            .delete_messages(transcript.peer, &[transcript.message_id])
            .await
        {
            eprintln!("Failed to delete transcripted message: {error}");
        }
    }
}
