use std::{sync::LazyLock, time::Duration};

use grammers_mtsender::ConnectionParams;

use crate::dotenv::{
    from_env, from_env_default, from_env_default_parse, from_env_parse, from_env_some,
};

#[derive(Clone, Debug)]
pub struct Config {
    pub user_api: ApiConfig,
    pub bot_api: ApiConfig,
    pub bots: Vec<BotConfig>,
    pub user_phone: String,
    pub user_session: String,
    pub timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct BotConfig {
    pub token: String,
    pub session: String,
}

pub static CONFIG: LazyLock<Config> = LazyLock::new(|| {
    let user_api = ApiConfig::from_env_user();
    let bot_api = ApiConfig::from_env_bot();
    let bots = BotConfig::from_env();
    let user_phone = from_env(&["USER_PHONE"]);
    let user_session = from_env_default(&["USER_SESSION"], "speech-user.session");
    let timeout_secs: u64 = from_env_default_parse(&["TRANSCRIBE_TIMEOUT_SECS"], "120");

    Config {
        user_api,
        bot_api,
        bots,
        user_phone,
        user_session,
        timeout: Duration::from_secs(timeout_secs),
    }
});

#[derive(Clone, Debug)]
pub struct ApiConfig {
    pub api_id: i32,
    pub api_hash: String,
    pub connection: ConnectionOverrides,
}

impl BotConfig {
    fn from_env() -> Vec<Self> {
        let tokens = split_list(&from_env_default(&["BOT_TOKENS"], ""));
        let bot_session_mask = from_env_default(&["BOT_SESSION_MASK"], "bot-*.session");
        tokens
            .into_iter()
            .enumerate()
            .map(|(index, token)| Self {
                token,
                session: bot_session_mask.replace('*', &index.to_string()),
            })
            .collect()
    }
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
        .collect()
}

#[derive(Clone, Debug, Default)]
pub struct ConnectionOverrides {
    device_model: Option<String>,
    system_version: Option<String>,
    app_version: Option<String>,
    lang_code: Option<String>,
    system_lang_code: Option<String>,
    proxy_url: Option<String>,
}

impl ApiConfig {
    fn from_env_user() -> Self {
        let api_id = from_env_parse(&["USER_API_ID", "API_ID", "TG_ID"]);
        let api_hash = from_env(&["USER_API_HASH", "API_HASH", "TG_HASH"]);

        let connection = ConnectionOverrides {
            device_model: from_env_some(&["USER_DEVICE_MODEL", "DEVICE_MODEL"]),
            system_version: from_env_some(&["USER_SYSTEM_VERSION", "SYSTEM_VERSION"]),
            app_version: from_env_some(&["USER_APP_VERSION", "APP_VERSION"]),
            lang_code: from_env_some(&["USER_LANG_CODE", "LANG_CODE"]),
            system_lang_code: from_env_some(&["USER_SYSTEM_LANG_CODE", "SYSTEM_LANG_CODE"]),
            proxy_url: from_env_some(&["USER_PROXY_URL", "PROXY_URL", "PROXY"]),
        };

        Self {
            api_id,
            api_hash,
            connection,
        }
    }
    fn from_env_bot() -> Self {
        let api_id = from_env_parse(&["BOT_API_ID", "API_ID", "TG_ID"]);
        let api_hash = from_env(&["BOT_API_HASH", "API_HASH", "TG_HASH"]);

        let connection = ConnectionOverrides {
            device_model: from_env_some(&["BOT_DEVICE_MODEL", "DEVICE_MODEL"]),
            system_version: from_env_some(&["BOT_SYSTEM_VERSION", "SYSTEM_VERSION"]),
            app_version: from_env_some(&["BOT_APP_VERSION", "APP_VERSION"]),
            lang_code: from_env_some(&["BOT_LANG_CODE", "LANG_CODE"]),
            system_lang_code: from_env_some(&["BOT_SYSTEM_LANG_CODE", "SYSTEM_LANG_CODE"]),
            proxy_url: from_env_some(&["BOT_PROXY_URL", "PROXY_URL", "PROXY"]),
        };

        Self {
            api_id,
            api_hash,
            connection,
        }
    }
}

impl ConnectionOverrides {
    pub fn to_params(&self) -> ConnectionParams {
        let mut params = ConnectionParams::default();
        if let Some(value) = &self.device_model {
            params.device_model = value.clone();
        }
        if let Some(value) = &self.system_version {
            params.system_version = value.clone();
        }
        if let Some(value) = &self.app_version {
            params.app_version = value.clone();
        }
        if let Some(value) = &self.lang_code {
            params.lang_code = value.clone();
        }
        if let Some(value) = &self.system_lang_code {
            params.system_lang_code = value.clone();
        }
        if let Some(value) = &self.proxy_url {
            params.proxy_url = Some(value.clone());
        }
        params
    }
}
