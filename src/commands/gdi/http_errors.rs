//! Maps the deslicer-ai CLI GDI error contract onto `CliError`.

use serde::Deserialize;

use crate::errors::CliError;

#[derive(Debug, Deserialize)]
struct ErrorBody {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    run_id: Option<String>,
    #[serde(default, rename = "runId")]
    run_id_camel: Option<String>,
}

pub fn map_error_body(status: reqwest::StatusCode, body: &str, retry_after_secs: u64) -> CliError {
    let parsed: Option<ErrorBody> = serde_json::from_str(body).ok();
    let code = parsed.as_ref().and_then(|b| b.error.as_deref());
    let run_id = parsed.as_ref().and_then(|b| {
        b.run_id
            .as_deref()
            .or(b.run_id_camel.as_deref())
            .map(str::to_string)
    });
    let message = parsed
        .as_ref()
        .and_then(|b| b.message.as_deref())
        .filter(|m| !m.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("GDI request failed (HTTP {})", status.as_u16()));
    let with_run = match run_id {
        Some(id) => format!("{message}\nrun_id: {id}"),
        None => message,
    };

    match code {
        Some("unauthorized") => CliError::DeviceSessionRequired(format!(
            "{with_run}\nRun `deslicer auth login` to start a new device session."
        )),
        Some("run_not_found") => CliError::InvalidInput(format!(
            "{with_run}\nRun `deslicer gdi list` to rediscover run ids."
        )),
        Some("invalid_request") => CliError::InvalidInput(with_run),
        Some("access_denied") => CliError::DeviceSessionRequired(format!(
            "{with_run}\nThis CLI session cannot run GDI in the current team."
        )),
        Some("conflict") => CliError::InvalidInput(with_run),
        Some("workflow_unavailable") => CliError::BackendUnavailable(with_run),
        Some(_) => CliError::Other(with_run),
        None if status == reqwest::StatusCode::TOO_MANY_REQUESTS => {
            CliError::RateLimited { retry_after_secs }
        }
        None if status.is_server_error() => CliError::BackendUnavailable(status.to_string()),
        None if status == reqwest::StatusCode::NOT_FOUND && looks_like_html(body) => {
            CliError::EndpointNotAvailable(
                "this portal has no CLI GDI API (`/api/cli/gdi`).".into(),
            )
        }
        None if status == reqwest::StatusCode::UNAUTHORIZED => CliError::DeviceSessionRequired(
            "GDI requires a device session. Run `deslicer auth login`.".into(),
        ),
        None => CliError::Other(with_run),
    }
}

fn looks_like_html(body: &str) -> bool {
    let trimmed = body.trim_start();
    trimmed.starts_with('<') || trimmed.contains("<!DOCTYPE") || trimmed.contains("<html")
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::StatusCode;

    #[test]
    fn html_404_is_endpoint_not_available() {
        let err = map_error_body(StatusCode::NOT_FOUND, "<html>missing</html>", 60);
        assert!(matches!(err, CliError::EndpointNotAvailable(_)));
        assert_eq!(err.exit_code(), 15);
    }

    #[test]
    fn run_not_found_points_at_list() {
        let err = map_error_body(
            StatusCode::NOT_FOUND,
            r#"{"error":"run_not_found","message":"No GDI run matches that id for this session."}"#,
            60,
        );
        let text = err.to_string();
        assert!(text.contains("gdi list"), "{text}");
        assert_eq!(err.exit_code(), 2);
    }

    #[test]
    fn access_denied_requires_device_session() {
        let err = map_error_body(
            StatusCode::FORBIDDEN,
            r#"{"error":"access_denied","message":"This CLI session cannot run GDI in the current team."}"#,
            60,
        );
        assert!(matches!(err, CliError::DeviceSessionRequired(_)));
        assert_eq!(err.exit_code(), 4);
    }

    #[test]
    fn conflict_is_invalid_input() {
        let err = map_error_body(
            StatusCode::CONFLICT,
            r#"{"error":"conflict","message":"Change --revision to start a new target set."}"#,
            60,
        );
        assert!(matches!(err, CliError::InvalidInput(_)));
        assert_eq!(err.exit_code(), 2);
    }
}
