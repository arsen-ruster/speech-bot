use grammers_client::{Client, peer::User};
use grammers_session::types::PeerRef;
use grammers_tl_types as tl;

pub async fn resolve_premium_user_peer(
    bot: &Client,
    user: &Client,
    bot_me: &User,
    user_me: &User,
) -> PeerRef {
    let user_username = user_me
        .username()
        .unwrap_or_else(|| panic!("Logined user must have username"));
    let peer = bot
        .resolve_username(user_username)
        .await
        .unwrap_or_else(|error| {
            panic!("Failed to resolve username of logged in user by bot: {error}")
        })
        .unwrap_or_else(|| panic!("Failed to find user username"));

    if let Some(peer) = peer.to_ref().await {
        let result = bot
            .invoke(&tl::functions::messages::SetTyping {
                peer: peer.into(),
                top_msg_id: None,
                action: tl::enums::SendMessageAction::SendMessageTypingAction,
            })
            .await;
        if result.is_ok() {
            return peer;
        }
    }

    eprintln!("Пользователь запускает бота...");
    // Если resolve_username вернул peer без auth, значит, вероятно, пользователь не писал боту
    let bot_username = bot_me
        .username()
        .unwrap_or_else(|| panic!("logined bot must have username"));

    let bot_peer = user
        .resolve_username(bot_username)
        .await
        .unwrap_or_else(|error| {
            panic!("Failed to resolve username of logged in bot by user: {error}")
        })
        .unwrap_or_else(|| panic!("Failed to find bot username"));

    let bot_peer = bot_peer
        .to_ref()
        .await
        .unwrap_or_else(|| panic!("Failed to get bot peer by user"));
    user.send_message(bot_peer, "/start")
        .await
        .unwrap_or_else(|error| panic!("Failed to send /start message to bot: {error}"));

    let peer = bot
        .resolve_username(user_username)
        .await
        .unwrap_or_else(|error| {
            panic!("Failed to resolve username of logged in user by bot: {error}")
        })
        .unwrap_or_else(|| panic!("Failed to find user username"));

    if let Some(peer) = peer.to_ref().await {
        return peer;
    }
    panic!("Failed to get user peer by bot")
}
