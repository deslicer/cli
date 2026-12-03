use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::commands::auth::format::print_output;
use crate::environment_name::is_valid_environment_name;
use crate::errors::CliError;
use crate::interactive;
use crate::token_store::StoredSession;
use crate::Ctx;

const POLL_TIMEOUT: Duration = Duration::from_secs(900);

#[derive(Debug, Deserialize)]
struct StartResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default)]
    verification_uri_complete: Option<String>,
    interval: u64,
    expires_in: u64,
}

#[derive(Debug, Deserialize)]
struct TokenSuccess {
    cli_session_token: String,
    expires_at: String,
    tenant_id: String,
    display_name: String,
    /// Present on current DAI; old portals omit the field.
    #[serde(default)]
    tenant_slug: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenError {
    error: String,
    interval: Option<u64>,
}

pub async fn login_device_session(ctx: &Ctx) -> Result<StoredSession, CliError> {
    // Default: poll on a TTY; under --no-input / CI, emit codes and exit pending.
    login_device_session_with_poll(ctx, !interactive::is_non_interactive()).await
}

pub async fn login_device_session_with_poll(
    ctx: &Ctx,
    poll: bool,
) -> Result<StoredSession, CliError> {
    if poll {
        if let Some(saved) = load_pending_device(ctx)? {
            // Resume must show the code and URL. An interactive login used to
            // poll with no prompt and without opening the browser.
            show_device_challenge(ctx, &saved);
            return finish_poll(ctx, &saved).await;
        }
    }

    let start_url = join_api(&ctx.deslicer_api_url, "api/cli/device/start")?;
    crate::http::assert_url_allowed(&start_url)?;
    let http = crate::http::client();
    let start_res = http
        .post(start_url)
        .json(&json!({
            "client": "dap-cli",
            "version": env!("CARGO_PKG_VERSION"),
        }))
        .send()
        .await
        .map_err(|e| CliError::Transport(e.to_string()))?;
    if !start_res.status().is_success() {
        return Err(device_http_error(start_res.status(), start_res.headers()));
    }
    let started: StartResponse = start_res
        .json()
        .await
        .map_err(|e| CliError::Transport(format!("invalid device start JSON: {e}")))?;

    print_device_instructions(&started);
    maybe_open_browser(ctx, &started);

    if !poll {
        save_pending_device(ctx, &started)?;
        print_device_pending(ctx, &started);
        return Err(CliError::AuthPending(device_pending_message()));
    }

    // Under --no-input / CI with --wait, human instructions are skipped above.
    // Emit the structured pending payload before polling so agents can surface
    // the user code / URL while approval is in flight (PR #249 review).
    if interactive::is_non_interactive() {
        print_device_pending(ctx, &started);
    }

    finish_poll(ctx, &started).await
}

fn device_http_error(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
) -> CliError {
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return CliError::RateLimited {
            retry_after_secs: crate::observer_client::retry_after_header(headers).unwrap_or(30),
        };
    }
    if status.is_server_error() {
        return CliError::BackendUnavailable(status.as_u16().to_string());
    }
    CliError::Other(format!("device start failed: HTTP {status}"))
}

enum PollError {
    /// Transient failure. Leave `device-pending.json` so `--wait` can resume.
    Keep(CliError),
    /// The token endpoint rejected this device code. Drop the pending file.
    Clear(CliError),
}

async fn finish_poll(ctx: &Ctx, started: &StartResponse) -> Result<StoredSession, CliError> {
    match poll_for_token(ctx, started).await {
        Ok(session) => {
            clear_pending_device();
            Ok(session)
        }
        Err(PollError::Clear(err)) => {
            clear_pending_device();
            Err(err)
        }
        Err(PollError::Keep(err)) => Err(err),
    }
}

/// `expired_token`, `access_denied`, and `invalid_grant` end this device code.
/// Other token-endpoint codes stay pending until `expires_in`.
fn token_terminal_error(code: &str) -> PollError {
    let error = match code {
        "expired_token" => {
            CliError::Other("device code expired; run `deslicer auth login` again".into())
        }
        "access_denied" => CliError::Other("device login was denied in the portal".into()),
        other => CliError::Other(format!("device token failed: {other}")),
    };
    if matches!(code, "expired_token" | "access_denied" | "invalid_grant") {
        PollError::Clear(error)
    } else {
        PollError::Keep(error)
    }
}

/// Human instructions on a TTY, plus the structured pending payload for agents.
fn show_device_challenge(ctx: &Ctx, started: &StartResponse) {
    print_device_instructions(started);
    maybe_open_browser(ctx, started);
    if interactive::is_non_interactive() {
        print_device_pending(ctx, started);
    }
}

fn print_device_instructions(started: &StartResponse) {
    if interactive::is_non_interactive() {
        // Codes also go to the structured pending payload / JSON stdout path.
        return;
    }
    if let Some(complete) = &started.verification_uri_complete {
        eprintln!("Open {complete} to approve this CLI.");
        eprintln!(
            "Or enter code {} at {}",
            started.user_code, started.verification_uri
        );
    } else {
        eprintln!(
            "Open {} and enter code: {}",
            started.verification_uri, started.user_code
        );
    }
}

/// AWS SSO-style: launch the default browser only when interactive.
fn maybe_open_browser(ctx: &Ctx, started: &StartResponse) {
    if interactive::is_non_interactive() {
        return;
    }
    let url = started
        .verification_uri_complete
        .as_deref()
        .unwrap_or(started.verification_uri.as_str());
    if let Err(err) = crate::commands::docs::open::open_url(url, Some(&ctx.deslicer_api_url)) {
        eprintln!("Could not open browser ({err}); open the URL above manually.");
    }
}

fn print_device_pending(ctx: &Ctx, started: &StartResponse) {
    let output = json!({
        "user_code": started.user_code,
        "verification_uri": started.verification_uri,
        "verification_uri_complete": started.verification_uri_complete,
        "logged_in": false,
        "pending": true,
    });
    print_output(
        ctx.log_format,
        &output,
        &format!(
            "Device code: {}\nApprove at: {}\n",
            started.user_code, started.verification_uri
        ),
    );
}

fn device_pending_message() -> String {
    "device login pending portal approval; re-run with --wait to poll, or set \
     OBSERVER_API_URL with DESLICER_API_TOKEN for automation"
        .to_string()
}

#[derive(Debug, Serialize, Deserialize)]
struct PendingDeviceLogin {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default)]
    verification_uri_complete: Option<String>,
    interval: u64,
    expires_in: u64,
    started_unix: u64,
    api_url: String,
}

fn pending_device_path() -> Result<std::path::PathBuf, CliError> {
    let creds = crate::token_store::default_credentials_path()?;
    let dir = creds
        .parent()
        .ok_or_else(|| CliError::Other("credentials path has no parent".into()))?;
    Ok(dir.join("device-pending.json"))
}

fn save_pending_device(ctx: &Ctx, started: &StartResponse) -> Result<(), CliError> {
    let path = pending_device_path()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| CliError::Other(format!("create config dir: {e}")))?;
    }
    let pending = PendingDeviceLogin {
        device_code: started.device_code.clone(),
        user_code: started.user_code.clone(),
        verification_uri: started.verification_uri.clone(),
        verification_uri_complete: started.verification_uri_complete.clone(),
        interval: started.interval,
        expires_in: started.expires_in,
        started_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        api_url: ctx.deslicer_api_url.to_string(),
    };
    let bytes = serde_json::to_vec(&pending)
        .map_err(|e| CliError::Other(format!("encode pending device login: {e}")))?;
    crate::token_store::write_private_file(&path, &bytes)
}

fn load_pending_device(ctx: &Ctx) -> Result<Option<StartResponse>, CliError> {
    let path = pending_device_path()?;
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(CliError::Other(format!("read pending device login: {err}"))),
    };
    let pending: PendingDeviceLogin = match serde_json::from_slice(&bytes) {
        Ok(pending) => pending,
        Err(_) => {
            clear_pending_device();
            return Ok(None);
        }
    };
    if pending.api_url.trim_end_matches('/') != ctx.deslicer_api_url.as_str().trim_end_matches('/')
    {
        return Ok(None);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if now.saturating_sub(pending.started_unix) >= pending.expires_in {
        clear_pending_device();
        return Ok(None);
    }
    Ok(Some(StartResponse {
        device_code: pending.device_code,
        user_code: pending.user_code,
        verification_uri: pending.verification_uri,
        verification_uri_complete: pending.verification_uri_complete,
        interval: pending.interval,
        expires_in: pending
            .expires_in
            .saturating_sub(now.saturating_sub(pending.started_unix)),
    }))
}

pub(crate) fn clear_pending_device_login() {
    clear_pending_device();
}

fn clear_pending_device() {
    if let Ok(path) = pending_device_path() {
        let _ = std::fs::remove_file(path);
    }
}

async fn poll_for_token(ctx: &Ctx, started: &StartResponse) -> Result<StoredSession, PollError> {
    let token_url =
        join_api(&ctx.deslicer_api_url, "api/cli/device/token").map_err(PollError::Keep)?;
    crate::http::assert_url_allowed(&token_url).map_err(PollError::Keep)?;
    let http = crate::http::client();
    let deadline =
        Instant::now() + Duration::from_secs(started.expires_in.min(POLL_TIMEOUT.as_secs()));
    let mut interval = Duration::from_secs(started.interval.max(1));

    while Instant::now() < deadline {
        tokio::time::sleep(interval).await;
        let response = http
            .post(token_url.clone())
            .json(&json!({ "device_code": started.device_code }))
            .send()
            .await
            .map_err(|e| PollError::Keep(CliError::Transport(e.to_string())))?;
        if response.status().is_server_error()
            || response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
        {
            return Err(PollError::Keep(device_http_error(
                response.status(),
                response.headers(),
            )));
        }
        if response.status().is_success() {
            let body: TokenSuccess = response.json().await.map_err(|e| {
                PollError::Keep(CliError::Transport(format!(
                    "invalid device token JSON: {e}"
                )))
            })?;
            let observer_api_url = join_api(&ctx.deslicer_api_url, "api/cli/observer/")
                .map_err(PollError::Keep)?
                .to_string();
            return Ok(StoredSession {
                cli_session_token: body.cli_session_token,
                expires_at: body.expires_at,
                tenant_id: body.tenant_id,
                display_name: body.display_name,
                observer_api_url,
                tenant_slug: persistable_tenant_slug(body.tenant_slug.as_deref()),
                deslicer_api_url: Some(ctx.deslicer_api_url.to_string()),
            });
        }
        let err_body: TokenError = response.json().await.unwrap_or_else(|_| TokenError {
            error: "invalid_grant".into(),
            interval: None,
        });
        match err_body.error.as_str() {
            "authorization_pending" => {}
            "slow_down" => {
                interval = Duration::from_secs(err_body.interval.unwrap_or(interval.as_secs() + 5));
            }
            code => return Err(token_terminal_error(code)),
        }
    }
    Err(PollError::Keep(CliError::Other(
        "timed out waiting for portal approval".into(),
    )))
}

pub(crate) fn join_api(base: &url::Url, path: &str) -> Result<url::Url, CliError> {
    crate::http::join_api_path(base, path)
}

/// Persist only a usable Observer env name. UUID / missing / garbage → None
/// so init/inventory keep requiring `--environment` against old DAI.
fn persistable_tenant_slug(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || looks_like_uuid(trimmed) {
        return None;
    }
    if !is_valid_environment_name(trimmed) {
        return None;
    }
    Some(trimmed.to_string())
}

fn looks_like_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes[8] == b'-'
        && bytes[13] == b'-'
        && bytes[18] == b'-'
        && bytes[23] == b'-'
        && value.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::LogFormat;
    use serde_json::json;
    use url::Url;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    struct RestoreVar {
        key: &'static str,
        previous: Option<String>,
    }

    impl RestoreVar {
        fn set(key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
            let previous = std::env::var(key).ok();
            std::env::set_var(key, value);
            Self { key, previous }
        }
    }

    impl Drop for RestoreVar {
        fn drop(&mut self) {
            match self.previous.take() {
                Some(previous) => std::env::set_var(self.key, previous),
                None => std::env::remove_var(self.key),
            }
        }
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn login_polls_until_session_token() {
        // Success clears device-pending.json. Hold the shared env lock and a
        // private config dir so that delete cannot land in another test's dir.
        let _env = crate::observer_token::ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "deslicer-device-pending-poll-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _config = RestoreVar::set("DESLICER_CONFIG_DIR", &dir);

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/start"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "device_code": "devcode1234567890abcd",
                "user_code": "ABCD-EFGH",
                "verification_uri": "https://app.deslicer.ai/dashboard/cli-auth",
                "verification_uri_complete": "https://app.deslicer.ai/dashboard/cli-auth?user_code=ABCD-EFGH",
                "interval": 1,
                "expires_in": 60
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "cli_session_token": format!("dslcli_{}", "ab".repeat(32)),
                "expires_at": "2099-01-01T00:00:00.000Z",
                "tenant_id": "tenant-1",
                "display_name": "Ada"
            })))
            .mount(&server)
            .await;

        let ctx = Ctx {
            deslicer_api_url: Url::parse(&format!("{}/", server.uri())).unwrap(),
            observer_api_url: None,
            ci_override: None,
            log_format: LogFormat::Human,
        };
        let session = login_device_session_with_poll(&ctx, true).await.unwrap();
        assert_eq!(session.display_name, "Ada");
        assert_eq!(session.tenant_id, "tenant-1");
        assert_eq!(session.tenant_slug, None);
        assert!(session.observer_api_url.ends_with("/api/cli/observer/"));
        assert_eq!(
            session.deslicer_api_url.as_deref(),
            Some(ctx.deslicer_api_url.as_str())
        );
        assert!(session.cli_session_token.starts_with("dslcli_"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn device_start_503_is_retryable() {
        let err = device_http_error(
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            &reqwest::header::HeaderMap::new(),
        );
        assert!(matches!(err, CliError::BackendUnavailable(_)));
        assert_eq!(err.exit_code(), 10);
        assert!(err.retryable());
    }

    #[test]
    fn device_start_429_uses_retry_after_header() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            reqwest::header::RETRY_AFTER,
            reqwest::header::HeaderValue::from_static("17"),
        );
        let err = device_http_error(reqwest::StatusCode::TOO_MANY_REQUESTS, &headers);
        assert!(matches!(
            err,
            CliError::RateLimited {
                retry_after_secs: 17
            }
        ));
        let fallback = device_http_error(
            reqwest::StatusCode::TOO_MANY_REQUESTS,
            &reqwest::header::HeaderMap::new(),
        );
        assert!(matches!(
            fallback,
            CliError::RateLimited {
                retry_after_secs: 30
            }
        ));
    }

    #[test]
    fn terminal_token_codes_clear_pending_and_other_codes_do_not() {
        assert!(matches!(
            token_terminal_error("expired_token"),
            PollError::Clear(_)
        ));
        assert!(matches!(
            token_terminal_error("access_denied"),
            PollError::Clear(_)
        ));
        assert!(matches!(
            token_terminal_error("invalid_grant"),
            PollError::Clear(_)
        ));
        assert!(matches!(
            token_terminal_error("temporarily_unavailable"),
            PollError::Keep(_)
        ));
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn wait_resumes_the_code_from_no_wait() {
        let _env = crate::observer_token::ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir =
            std::env::temp_dir().join(format!("deslicer-device-pending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _config = RestoreVar::set("DESLICER_CONFIG_DIR", &dir);

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/start"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "device_code": "devcode1234567890abcd",
                "user_code": "CQGX-BD7D",
                "verification_uri": "https://ops.deslicer.show/dashboard/cli-auth",
                "verification_uri_complete": "https://ops.deslicer.show/dashboard/cli-auth?user_code=CQGX-BD7D",
                "interval": 1,
                "expires_in": 600
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "cli_session_token": format!("dslcli_{}", "cd".repeat(32)),
                "expires_at": "2099-01-01T00:00:00.000Z",
                "tenant_id": "tenant-1",
                "display_name": "Ada",
                "tenant_slug": "dap-102"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let ctx = Ctx {
            deslicer_api_url: Url::parse(&format!("{}/", server.uri())).unwrap(),
            observer_api_url: None,
            ci_override: None,
            log_format: LogFormat::Json,
        };
        let pending = login_device_session_with_poll(&ctx, false)
            .await
            .unwrap_err();
        assert_eq!(pending.exit_code(), 4);
        let session = login_device_session_with_poll(&ctx, true).await.unwrap();
        assert_eq!(session.display_name, "Ada");
        assert!(!pending_device_path().unwrap().exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn expired_token_clears_pending_and_server_error_keeps_it() {
        let _env = crate::observer_token::ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "deslicer-device-pending-terminal-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _config = RestoreVar::set("DESLICER_CONFIG_DIR", &dir);

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/start"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "device_code": "devcode1234567890abcd",
                "user_code": "CQGX-BD7D",
                "verification_uri": "https://ops.deslicer.show/dashboard/cli-auth",
                "interval": 1,
                "expires_in": 600
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error": "expired_token"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let ctx = Ctx {
            deslicer_api_url: Url::parse(&format!("{}/", server.uri())).unwrap(),
            observer_api_url: None,
            ci_override: None,
            log_format: LogFormat::Json,
        };
        let pending = login_device_session_with_poll(&ctx, false)
            .await
            .unwrap_err();
        assert!(matches!(pending, CliError::AuthPending(_)));
        assert!(pending_device_path().unwrap().exists());
        let expired = login_device_session_with_poll(&ctx, true)
            .await
            .unwrap_err();
        assert!(matches!(expired, CliError::Other(_)));
        assert!(!pending_device_path().unwrap().exists());

        let down = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/start"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "device_code": "devcode1234567890abcd",
                "user_code": "CQGX-BD7D",
                "verification_uri": "https://ops.deslicer.show/dashboard/cli-auth",
                "interval": 1,
                "expires_in": 600
            })))
            .expect(1)
            .mount(&down)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/token"))
            .respond_with(ResponseTemplate::new(503))
            .expect(1)
            .mount(&down)
            .await;
        let down_ctx = Ctx {
            deslicer_api_url: Url::parse(&format!("{}/", down.uri())).unwrap(),
            observer_api_url: None,
            ci_override: None,
            log_format: LogFormat::Json,
        };
        let _ = login_device_session_with_poll(&down_ctx, false)
            .await
            .unwrap_err();
        let kept = login_device_session_with_poll(&down_ctx, true)
            .await
            .unwrap_err();
        assert!(matches!(kept, CliError::BackendUnavailable(_)));
        assert!(pending_device_path().unwrap().exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn poll_timeout_keeps_pending_device_file() {
        let _env = crate::observer_token::ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "deslicer-device-pending-timeout-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _config = RestoreVar::set("DESLICER_CONFIG_DIR", &dir);

        let ctx = Ctx {
            deslicer_api_url: Url::parse("http://127.0.0.1:9/").unwrap(),
            observer_api_url: None,
            ci_override: None,
            log_format: LogFormat::Json,
        };
        let started = StartResponse {
            device_code: "devcode1234567890abcd".into(),
            user_code: "CQGX-BD7D".into(),
            verification_uri: "http://127.0.0.1:9/cli-auth".into(),
            verification_uri_complete: None,
            interval: 1,
            expires_in: 600,
        };
        save_pending_device(&ctx, &started).unwrap();
        let path = pending_device_path().unwrap();
        assert!(path.exists());

        // expires_in 0 ends the poll before any request. The on-disk file still
        // has the saved lifetime, and a timeout must not delete it.
        let timing_out = StartResponse {
            expires_in: 0,
            ..started
        };
        let timed_out = finish_poll(&ctx, &timing_out).await.unwrap_err();
        assert!(matches!(timed_out, CliError::Other(ref msg) if msg.contains("timed out")));
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn logout_removes_pending_device_file() {
        let _env = crate::observer_token::ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "deslicer-device-pending-logout-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _config = RestoreVar::set("DESLICER_CONFIG_DIR", &dir);
        let _store = RestoreVar::set("DESLICER_TOKEN_STORE", "file");
        std::fs::write(dir.join("device-pending.json"), b"{}").unwrap();

        let ctx = Ctx {
            deslicer_api_url: Url::parse("https://ops.deslicer.show/").unwrap(),
            observer_api_url: None,
            ci_override: None,
            log_format: LogFormat::Json,
        };
        let code =
            crate::commands::auth::logout::run(ctx, crate::commands::auth::logout::Args {}).await;
        assert_eq!(code, 0);
        assert!(!dir.join("device-pending.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_success_deserializes_optional_tenant_slug() {
        let with_slug: TokenSuccess = serde_json::from_value(json!({
            "cli_session_token": "dslcli_ab",
            "expires_at": "2099-01-01T00:00:00.000Z",
            "tenant_id": "2fb5ef22-12ad-4d20-9e0f-4736f47953bb",
            "display_name": "Ada",
            "tenant_slug": "dap-102"
        }))
        .unwrap();
        assert_eq!(
            persistable_tenant_slug(with_slug.tenant_slug.as_deref()).as_deref(),
            Some("dap-102")
        );

        let omitted: TokenSuccess = serde_json::from_value(json!({
            "cli_session_token": "dslcli_ab",
            "expires_at": "2099-01-01T00:00:00.000Z",
            "tenant_id": "2fb5ef22-12ad-4d20-9e0f-4736f47953bb",
            "display_name": "Ada"
        }))
        .unwrap();
        assert_eq!(omitted.tenant_slug, None);

        let uuid_slug: TokenSuccess = serde_json::from_value(json!({
            "cli_session_token": "dslcli_ab",
            "expires_at": "2099-01-01T00:00:00.000Z",
            "tenant_id": "2fb5ef22-12ad-4d20-9e0f-4736f47953bb",
            "display_name": "Ada",
            "tenant_slug": "2fb5ef22-12ad-4d20-9e0f-4736f47953bb"
        }))
        .unwrap();
        assert_eq!(
            persistable_tenant_slug(uuid_slug.tenant_slug.as_deref()),
            None
        );
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn no_wait_prints_pending_and_returns_auth_pending() {
        let _env = crate::observer_token::ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "deslicer-device-pending-no-wait-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _config = RestoreVar::set("DESLICER_CONFIG_DIR", &dir);

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/start"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "device_code": "devcode1234567890abcd",
                "user_code": "ABCD-EFGH",
                "verification_uri": "https://app.deslicer.ai/dashboard/cli-auth",
                "verification_uri_complete": "https://app.deslicer.ai/dashboard/cli-auth?user_code=ABCD-EFGH",
                "interval": 1,
                "expires_in": 60
            })))
            .mount(&server)
            .await;

        let ctx = Ctx {
            deslicer_api_url: Url::parse(&format!("{}/", server.uri())).unwrap(),
            observer_api_url: None,
            ci_override: None,
            log_format: LogFormat::Json,
        };
        let err = login_device_session_with_poll(&ctx, false)
            .await
            .expect_err("pending");
        assert!(matches!(err, CliError::AuthPending(_)));
        assert_eq!(err.exit_code(), 4);
        assert!(err.retryable());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    #[allow(clippy::await_holding_lock)]
    async fn login_persists_tenant_slug_from_token() {
        let _env = crate::observer_token::ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "deslicer-device-pending-slug-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let _config = RestoreVar::set("DESLICER_CONFIG_DIR", &dir);

        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/start"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "device_code": "devcode1234567890abcd",
                "user_code": "ABCD-EFGH",
                "verification_uri": "https://app.deslicer.ai/dashboard/cli-auth",
                "interval": 1,
                "expires_in": 60
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/api/cli/device/token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "cli_session_token": format!("dslcli_{}", "cd".repeat(32)),
                "expires_at": "2099-01-01T00:00:00.000Z",
                "tenant_id": "2fb5ef22-12ad-4d20-9e0f-4736f47953bb",
                "display_name": "Ada",
                "tenant_slug": "dap-102"
            })))
            .mount(&server)
            .await;

        let ctx = Ctx {
            deslicer_api_url: Url::parse(&format!("{}/", server.uri())).unwrap(),
            observer_api_url: None,
            ci_override: None,
            log_format: LogFormat::Human,
        };
        let session = login_device_session_with_poll(&ctx, true).await.unwrap();
        assert_eq!(session.tenant_slug.as_deref(), Some("dap-102"));
        assert_eq!(session.tenant_id, "2fb5ef22-12ad-4d20-9e0f-4736f47953bb");
        assert_eq!(
            session.deslicer_api_url.as_deref(),
            Some(ctx.deslicer_api_url.as_str())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
