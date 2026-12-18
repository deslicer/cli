//! HTTP client for the deslicer-ai CLI GDI endpoints.
//!
//! GDI runs live on deslicer-ai, so these calls use the device-session bearer
//! against `--deslicer-api-url`.

use serde::Serialize;
use serde_json::Value;

use crate::device_flow::join_api;
use crate::errors::CliError;
use crate::http::try_client;
use crate::session_portal::resolve_deslicer_api_url;
use crate::token_store::load_active_session;
use crate::Ctx;

use super::http_errors::map_error_body;

const GDI_PATH: &str = "api/cli/gdi";

pub struct GdiClient {
    base: url::Url,
    token: String,
    http: reqwest::Client,
}

impl GdiClient {
    pub fn from_ctx(ctx: &Ctx) -> Result<Self, CliError> {
        let session = load_active_session()?.ok_or_else(|| {
            CliError::DeviceSessionRequired(
                "no active device session. Run `deslicer auth login` first \
                 (GDI is not available with a static API token)."
                    .into(),
            )
        })?;
        crate::session_portal::reject_incompatible_session(ctx, &session)?;
        Ok(Self {
            base: resolve_deslicer_api_url(ctx, &session),
            token: session.cli_session_token,
            http: try_client()?,
        })
    }

    pub async fn list(&self, limit: Option<u32>, cursor: Option<&str>) -> Result<Value, CliError> {
        let mut url = self.endpoint(GDI_PATH)?;
        {
            let mut pairs = url.query_pairs_mut();
            if let Some(limit) = limit {
                pairs.append_pair("limit", &limit.to_string());
            }
            if let Some(cursor) = cursor {
                pairs.append_pair("cursor", cursor);
            }
        }
        let response = self
            .http
            .get(url)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| CliError::Transport(format!("list GDI runs: {e}")))?;
        self.decode(response, "list GDI runs").await
    }

    pub async fn command(&self, body: &impl Serialize) -> Result<Value, CliError> {
        let url = self.endpoint(GDI_PATH)?;
        let response = self
            .http
            .post(url)
            .bearer_auth(&self.token)
            .json(body)
            .send()
            .await
            .map_err(|e| CliError::Transport(format!("GDI command: {e}")))?;
        self.decode(response, "GDI command").await
    }

    fn endpoint(&self, path: &str) -> Result<url::Url, CliError> {
        join_api(&self.base, path)
    }

    async fn decode(&self, response: reqwest::Response, what: &str) -> Result<Value, CliError> {
        if !response.status().is_success() {
            return Err(self.error_from(response).await);
        }
        response
            .json()
            .await
            .map_err(|e| CliError::Transport(format!("decode {what}: {e}")))
    }

    async fn error_from(&self, response: reqwest::Response) -> CliError {
        let status = response.status();
        let retry_after = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(60);
        let body = response.text().await.unwrap_or_default();
        map_error_body(status, &body, retry_after)
    }
}
