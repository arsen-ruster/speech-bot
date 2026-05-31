use grammers_client::peer::User;
use grammers_client::{Client, SignInError};
use grammers_mtsender::SenderPool;
use grammers_session::storages::SqliteSession;
use std::io::{self, Write};
use std::sync::Arc;

use crate::env_config::{ApiConfig, CONFIG};
use crate::utils::ClientMethods;

pub async fn connect_client(
    session_path: &str,
    api: &ApiConfig,
) -> (
    Client,
    grammers_mtsender::SenderPoolFatHandle,
    tokio::sync::mpsc::UnboundedReceiver<grammers_session::updates::UpdatesLike>,
    tokio::task::JoinHandle<()>,
) {
    let session = SqliteSession::open(session_path)
        .await
        .unwrap_or_else(|error| panic!("Failed to create sqlite session {session_path}: {error}"));
    let session = Arc::new(session);
    let SenderPool {
        runner,
        updates,
        handle,
    } = SenderPool::with_configuration(session, api.api_id, api.connection.to_params());

    let client = Client::new(handle.clone());
    let runner = tokio::spawn(runner.run());

    (client, handle, updates, runner)
}

pub async fn sign_in_bot(client: &Client, bot_token: &str) -> Option<User> {
    if client.is_authorized_unchecked().await {
        return None;
    }

    eprintln!("Signing in bot...");
    let user = client
        .bot_sign_in(bot_token, &CONFIG.bot_api.api_hash)
        .await
        .unwrap_or_else(|error| panic!("Failed to sign in bot: {error}"));
    eprintln!("Bot logged in");
    Some(user)
}

pub async fn sign_in_user(client: &Client) -> Option<User> {
    if client.is_authorized_unchecked().await {
        return None;
    }

    eprintln!("Signing in user account...");
    let token = client
        .request_login_code(&CONFIG.user_phone, &CONFIG.user_api.api_hash)
        .await
        .unwrap_or_else(|error| panic!("failed to request Telegram login code: {error}"));

    let code = prompt("Telegram login code: ");
    let user = match client.sign_in(&token, code.trim()).await {
        Ok(result) => result,
        Err(SignInError::PasswordRequired(password_token)) => {
            let hint = password_token.hint().unwrap_or_default();

            let prompt_text = if hint.is_empty() {
                "Telegram 2FA password: ".to_string()
            } else {
                format!("Telegram 2FA password ({hint}): ")
            };
            let password = prompt(&prompt_text).trim_end_matches('\n').to_string();
            client
                .check_password(password_token, password)
                .await
                .unwrap_or_else(|error| panic!("Faled to login with password: {error}"))
        }
        Err(SignInError::SignUpRequired) => {
            panic!("this phone number must be registered with an official Telegram client first")
        }
        Err(err) => panic!("user sign-in failed: {err}"),
    };
    eprintln!("User logged in");
    Some(user)
}

fn prompt(label: &str) -> String {
    print!("{label}");
    io::stdout().flush().expect("Failed to flush stdout");

    let mut value = String::new();
    io::stdin()
        .read_line(&mut value)
        .unwrap_or_else(|error| panic!("Failed to read line during prompting {label}: {error}"));
    value
}
