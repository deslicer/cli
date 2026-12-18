//! Device-session client for DAI `/api/cli/*` JSON routes.

use serde_json::Value;

use crate::device_flow::join_api;
use crate::errors::CliError;
use crate::http::try_client;
use crate::session_portal::resolve_deslicer_api_url;
use crate::token_store::load_active_session;
use crate::Ctx;

pub struct PortalApiClient {
    base: url::Url,
    token: String,
    http: reqwest::Client,
    missing_route: &'static str,
}

impl PortalApiClient {
    pub fn from_ctx(ctx: &Ctx, missing_route: &'static str) -> Result<Self, CliError> {
        let session = load_active_session()?.ok_or_else(|| {
            CliError::DeviceSessionRequired(
                "no active device session. Run `deslicer auth login` first \
                 (this command is not available with a static API token)."
                    .into(),
            )
        })?;
        crate::session_portal::reject_incompatible_session(ctx, &session)?;
        Ok(Self {
            base: resolve_deslicer_api_url(ctx, &session),
            token: session.cli_session_token,
            http: try_client()?,
            missing_route,
        })
    }

    pub async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, CliError> {
        let mut url = join_api(&self.base, path)?;
        {
            let mut pairs = url.query_pairs_mut();
            for (key, value) in query {
                if !value.is_empty() {
                    pairs.append_pair(key, value);
                }
            }
        }
        let response = self
            .http
            .get(url)
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| CliError::Transport(format!("GET {path}: {e}")))?;
        self.decode(response, path).await
    }

    pub async fn post(&self, path: &str, body: &Value) -> Result<Value, CliError> {
        let url = join_api(&self.base, path)?;
        let response = self
            .http
            .post(url)
            .bearer_auth(&self.token)
            .json(body)
            .send()
            .await
            .map_err(|e| CliError::Transport(format!("POST {path}: {e}")))?;
        self.decode(response, path).await
    }

    async fn decode(&self, response: reqwest::Response, path: &str) -> Result<Value, CliError> {
        let status = response.status();
        if status.is_success() {
            return response
                .json()
                .await
                .map_err(|e| CliError::Transport(format!("decode {path}: {e}")));
        }
        let retry_after = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(60);
        let body = response.text().await.unwrap_or_default();
        Err(map_error(status, &body, retry_after, self.missing_route))
    }
}

fn map_error(
    status: reqwest::StatusCode,
    body: &str,
    retry_after_secs: u64,
    missing_route: &str,
) -> CliError {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let code = parsed
        .as_ref()
        .and_then(|v| v.get("error"))
        .and_then(|v| v.as_str());
    let message = parsed
        .as_ref()
        .and_then(|v| v.get("message").or_else(|| v.get("error")))
        .and_then(|v| v.as_str())
        .filter(|m| !m.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("portal request failed (HTTP {})", status.as_u16()));
    match code {
        Some("unauthorized") => CliError::DeviceSessionRequired(format!(
            "{message}\nRun `deslicer auth login` to start a new device session."
        )),
        Some("invalid_request") | Some("confirm_required") => CliError::InvalidInput(message),
        Some(_) => CliError::Other(message),
        None if status == reqwest::StatusCode::TOO_MANY_REQUESTS => {
            CliError::RateLimited { retry_after_secs }
        }
        None if status.is_server_error() => CliError::BackendUnavailable(status.to_string()),
        None if status == reqwest::StatusCode::NOT_FOUND && looks_like_html(body) => {
            CliError::EndpointNotAvailable(missing_route.into())
        }
        None if status == reqwest::StatusCode::UNAUTHORIZED => CliError::DeviceSessionRequired(
            "this command requires a device session. Run `deslicer auth login`.".into(),
        ),
        None => CliError::Other(message),
    }
}

fn looks_like_html(body: &str) -> bool {
    let trimmed = body.trim_start();
    trimmed.starts_with("<!") || trimmed.starts_with("<html")
}

pub fn print_value(ctx_json: bool, value: &Value) -> i32 {
    if ctx_json {
        match crate::json_doc::to_pretty_string(value) {
            Ok(json) => {
                println!("{json}");
                0
            }
            Err(err) => {
                eprintln!("failed to serialize JSON: {err}");
                1
            }
        }
    } else {
        match serde_json::to_string_pretty(value) {
            Ok(json) => {
                println!("{json}");
                0
            }
            Err(err) => {
                eprintln!("failed to serialize output: {err}");
                1
            }
        }
    }
}

pub fn dry_run(ctx_json: bool, action: &str, payload: Value) -> i32 {
    let mut doc = payload;
    if let Some(obj) = doc.as_object_mut() {
        obj.insert("dry_run".into(), Value::Bool(true));
        obj.insert("action".into(), Value::String(action.into()));
        obj.insert(
            "hint".into(),
            Value::String("pass --yes to apply this write".into()),
        );
    }
    print_value(ctx_json, &doc)
}
