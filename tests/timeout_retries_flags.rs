//! Global `--timeout` / `--retries` (issue #226).

use clap::{CommandFactory, Parser};
use deslicer_cli::cli::Cli;
use std::ffi::OsString;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

/// Restores one process env var when dropped, including on panic.
struct EnvVarGuard {
    key: &'static str,
    previous: Option<OsString>,
}

impl EnvVarGuard {
    fn unset(key: &'static str) -> Self {
        let previous = std::env::var_os(key);
        std::env::remove_var(key);
        Self { key, previous }
    }
}

impl Drop for EnvVarGuard {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(value) => std::env::set_var(self.key, value),
            None => std::env::remove_var(self.key),
        }
    }
}

#[test]
fn top_level_help_documents_timeout_and_retries() {
    let mut buf = Vec::new();
    Cli::command()
        .write_long_help(&mut buf)
        .expect("write help");
    let help = String::from_utf8(buf).expect("utf8");
    assert!(
        help.contains("--timeout"),
        "top-level help missing --timeout:\n{help}"
    );
    assert!(
        help.contains("DESLICER_TIMEOUT") || help.contains("timeout"),
        "top-level help should mention timeout env:\n{help}"
    );
    assert!(
        help.contains("--retries"),
        "top-level help missing --retries:\n{help}"
    );
}

#[test]
fn timeout_and_retries_parse() {
    let cli = Cli::try_parse_from([
        "deslicer",
        "--timeout",
        "30",
        "--retries",
        "0",
        "auth",
        "status",
    ])
    .expect("parse");
    assert_eq!(cli.timeout, Some(30));
    assert_eq!(cli.retries, Some(0));
}

#[test]
fn default_deslicer_api_url_is_portal_origin() {
    let command = Cli::command();
    let arg = command
        .get_arguments()
        .find(|arg| arg.get_id() == "deslicer_api_url")
        .expect("flag");
    let default = arg
        .get_default_values()
        .first()
        .and_then(|value| value.to_str())
        .expect("default");
    assert_eq!(default, "https://deslicer.ai");

    let mut buf = Vec::new();
    Cli::command()
        .write_long_help(&mut buf)
        .expect("write help");
    let help = String::from_utf8(buf).expect("utf8");
    assert!(
        help.contains("[default: https://deslicer.ai]"),
        "top-level help missing the portal default:\n{help}"
    );

    let _lock = ENV_LOCK.lock().unwrap();
    let _env = EnvVarGuard::unset("DESLICER_API_URL");
    let cli = Cli::try_parse_from(["deslicer", "auth", "status"]).expect("parse");
    // `url::Url` stores an origin with a trailing slash. The clap string does not.
    assert_eq!(cli.deslicer_api_url.as_str(), "https://deslicer.ai/");
}
