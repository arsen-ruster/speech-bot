use std::collections::HashMap;
use std::env;
use std::fmt::Display;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::str::FromStr;
use std::sync::LazyLock;

pub static USING_ENV_FILE: &str = ".env";

static ENV_FILE_DATA: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let mut map = HashMap::new();

    let path = Path::new(USING_ENV_FILE);
    if !path.is_file() {
        return map;
    }

    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) => {
            eprintln!("Failed to read {USING_ENV_FILE}: {error}");
            return map;
        }
    };

    let reader = BufReader::new(file);

    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();

        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if let Some((key, value)) = trimmed.split_once('=') {
            let key = key.trim().to_string();
            let mut value = value.trim();

            // Убираем кавычки
            if (value.starts_with('"') && value.ends_with('"'))
                || (value.starts_with('\'') && value.ends_with('\''))
            {
                value = &value[1..value.len() - 1];
            }

            map.insert(key, value.to_string());
        }
    }

    map
});

pub fn from_env_some(names: &[&str]) -> Option<String> {
    for name in names {
        if let Ok(val) = env::var(name) {
            return Some(val);
        }

        if let Some(val) = ENV_FILE_DATA.get(*name) {
            return Some(val.clone());
        }
    }

    None
}

/// Паникует если ключ не найден
pub fn from_env(names: &[&str]) -> String {
    for name in names {
        if let Ok(val) = env::var(name) {
            return val;
        }

        if let Some(val) = ENV_FILE_DATA.get(*name) {
            return val.clone();
        }
    }

    panic!("Environment variables '{names:?}' not found");
}

pub fn from_env_default(names: &[&str], default: &str) -> String {
    for name in names {
        if let Ok(val) = env::var(name) {
            return val;
        }

        if let Some(val) = ENV_FILE_DATA.get(*name) {
            return val.clone();
        }
    }

    default.to_string()
}

/// Паникует если ключ не найден
pub fn from_env_parse<ValueType>(names: &[&str]) -> ValueType
where
    ValueType: FromStr,
    <ValueType as FromStr>::Err: Display,
{
    let value = from_env(names);
    match value.clone().parse() {
        Ok(result) => result,
        Err(error) => {
            panic!("Failed to parse `{names:?}` value `{value}`: `{error}`")
        }
    }
}

pub fn from_env_default_parse<ValueType>(names: &[&str], default: &str) -> ValueType
where
    ValueType: FromStr,
    <ValueType as FromStr>::Err: Display,
{
    let value = from_env_default(names, default);
    match value.clone().parse() {
        Ok(result) => result,
        Err(error) => {
            panic!("Failed to parse `{names:?}` value `{value}`: `{error}`")
        }
    }
}
