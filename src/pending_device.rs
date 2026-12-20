//! Persist a pending device login so `auth login --wait` can poll the same code.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::errors::CliError;
use crate::token_store::{default_credentials_path, write_private_file};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingDeviceLogin {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default)]
    pub verification_uri_complete: Option<String>,
    pub interval: u64,
    pub expires_at_unix: u64,
    pub deslicer_api_url: String,
}

impl PendingDeviceLogin {
    pub fn is_active_for(&self, api_url: &str) -> bool {
        normalize_api_url(&self.deslicer_api_url) == normalize_api_url(api_url)
            && now_unix() < self.expires_at_unix
    }
}

pub fn pending_device_path() -> Result<PathBuf, CliError> {
    let credentials = default_credentials_path()?;
    Ok(credentials.with_file_name("pending-device.toml"))
}

pub fn load_pending_device_login() -> Result<Option<PendingDeviceLogin>, CliError> {
    let path = pending_device_path()?;
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)
        .map_err(|e| CliError::Other(format!("read pending device login: {e}")))?;
    let pending: PendingDeviceLogin = toml::from_str(&raw)
        .map_err(|e| CliError::Other(format!("parse pending device login: {e}")))?;
    Ok(Some(pending))
}

pub fn save_pending_device_login(pending: &PendingDeviceLogin) -> Result<(), CliError> {
    let path = pending_device_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| CliError::Other(format!("create config dir: {e}")))?;
    }
    let encoded = toml::to_string(pending)
        .map_err(|e| CliError::Other(format!("encode pending device login: {e}")))?;
    write_private_file(&path, encoded.as_bytes())
}

pub fn clear_pending_device_login() -> Result<(), CliError> {
    let path = pending_device_path()?;
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|e| CliError::Other(format!("remove pending device login: {e}")))?;
    }
    Ok(())
}

pub fn expires_at_unix(expires_in: u64) -> u64 {
    now_unix().saturating_add(expires_in)
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn normalize_api_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_matches_api_url_ignoring_trailing_slash() {
        let pending = PendingDeviceLogin {
            device_code: "dev".into(),
            user_code: "ABCD-EFGH".into(),
            verification_uri: "http://127.0.0.1:13005/dashboard/cli-auth".into(),
            verification_uri_complete: None,
            interval: 1,
            expires_at_unix: now_unix() + 60,
            deslicer_api_url: "http://127.0.0.1:13005/".into(),
        };
        assert!(pending.is_active_for("http://127.0.0.1:13005"));
        assert!(!pending.is_active_for("https://deslicer.ai"));
    }
}
