use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use claakecode_core::{AppError, Result};

use crate::{
    auth::{now_ms, write_auth_file},
    gemini_api::PROVIDER_ID,
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredAuth {
    provider: String,
    auth_mode: String,
    tokens: StoredTokens,
    last_validated_ms: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredTokens {
    api_key: String,
}

#[derive(Default)]
pub struct GeminiApiAuthStatus {
    pub key_preview: Option<String>,
    pub last_validated_ms: Option<i64>,
}

impl StoredAuth {
    fn status(&self) -> GeminiApiAuthStatus {
        let key = self.tokens.api_key.trim();
        let end: String = key
            .chars()
            .rev()
            .take(4)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        GeminiApiAuthStatus {
            key_preview: Some(if key.chars().count() > 12 {
                format!("••••{end}")
            } else {
                "••••".into()
            }),
            last_validated_ms: Some(self.last_validated_ms),
        }
    }
}

fn path() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("dev", "williampeynichou", "claakecode")
        .ok_or_else(|| AppError::Auth("unable to resolve local data directory".into()))?;
    Ok(dirs.data_local_dir().join("gemini-api-auth.json"))
}

fn load() -> Result<Option<StoredAuth>> {
    let bytes = match std::fs::read(path()?) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(AppError::Auth(format!(
                "unable to read Gemini API auth file: {err}"
            )))
        }
    };
    let mut auth: StoredAuth = serde_json::from_slice(&bytes)
        .map_err(|err| AppError::Auth(format!("invalid Gemini API auth file: {err}")))?;
    if auth.provider != PROVIDER_ID || auth.auth_mode != "api_key" {
        return Ok(None);
    }
    auth.tokens.api_key = auth.tokens.api_key.trim().to_owned();
    if auth.tokens.api_key.is_empty() {
        return Err(AppError::Auth(
            "Gemini API auth file is missing the API key".into(),
        ));
    }
    Ok(Some(auth))
}

pub fn load_default_api_key() -> Result<Option<String>> {
    Ok(load()?.map(|auth| auth.tokens.api_key))
}

pub fn load_default_auth_status() -> Result<GeminiApiAuthStatus> {
    Ok(load()?.map(|auth| auth.status()).unwrap_or_default())
}

pub fn save_default_api_key(api_key: &str) -> Result<GeminiApiAuthStatus> {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        return Err(AppError::Auth("Gemini API key cannot be empty".into()));
    }
    let auth = StoredAuth {
        provider: PROVIDER_ID.into(),
        auth_mode: "api_key".into(),
        tokens: StoredTokens {
            api_key: api_key.into(),
        },
        last_validated_ms: now_ms(),
    };
    write_auth_file(&path()?, &auth)?;
    Ok(auth.status())
}

pub fn delete_default_auth() -> Result<()> {
    match std::fs::remove_file(path()?) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(AppError::Auth(format!(
            "unable to delete Gemini API auth file: {err}"
        ))),
    }
}
