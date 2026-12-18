use serde_json::Value;

use crate::cli::LogFormat;
use crate::commands::pipeline::map_cli_error;
use crate::errors::CliError;
use crate::Ctx;

use super::client::GdiClient;

pub async fn print_command(ctx: Ctx, body: Value) -> i32 {
    match run_command(&ctx, body).await {
        Ok(code) => code,
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

pub async fn run_command(ctx: &Ctx, body: Value) -> Result<i32, CliError> {
    let client = GdiClient::from_ctx(ctx)?;
    let result = client.command(&body).await?;
    print_value(ctx.log_format, &result)?;
    Ok(0)
}

pub fn print_value(format: LogFormat, value: &Value) -> Result<(), CliError> {
    match format {
        LogFormat::Json => {
            let text = crate::json_doc::to_pretty_string(value)
                .map_err(|err| CliError::Other(format!("serialize GDI result: {err}")))?;
            println!("{text}");
        }
        LogFormat::Human => print!("{}", format_human(value)),
    }
    Ok(())
}

fn format_human(value: &Value) -> String {
    if let Some(run_id) = value.get("runId").and_then(Value::as_str) {
        let phase = value.get("phase").and_then(Value::as_str).unwrap_or("-");
        let mut lines = vec![format!("run_id: {run_id}"), format!("phase: {phase}")];
        if let Some(next) = value.get("nextAction").and_then(Value::as_str) {
            lines.push(format!("next_action: {next}"));
        }
        if let Some(path) = value.get("reviewPath").and_then(Value::as_str) {
            lines.push(format!("review_path: {path}"));
        }
        if let Some(status) = value.get("status").and_then(Value::as_str) {
            lines.push(format!("status: {status}"));
        }
        lines.push(String::new());
        return lines.join("\n");
    }
    match serde_json::to_string_pretty(value) {
        Ok(text) => format!("{text}\n"),
        Err(_) => "GDI command completed.\n".to_string(),
    }
}

pub fn parse_run_id(raw: &str) -> Result<String, CliError> {
    let trimmed = raw.trim();
    uuid::Uuid::parse_str(trimmed)
        .map(|_| trimmed.to_string())
        .map_err(|_| {
            CliError::InvalidInput(
                "run id must be a UUID. Run `deslicer gdi list` to rediscover run ids.".into(),
            )
        })
}
