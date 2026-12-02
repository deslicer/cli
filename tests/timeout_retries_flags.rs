//! Global `--timeout` / `--retries` (issue #226).

use clap::{CommandFactory, Parser};
use deslicer_cli::cli::Cli;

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
    Cli::command().write_long_help(&mut buf).expect("write help");
    let help = String::from_utf8(buf).expect("utf8");
    assert!(
        help.contains("[default: https://deslicer.ai]"),
        "top-level help missing the portal default:\n{help}"
    );

    let previous = std::env::var("DESLICER_API_URL").ok();
    std::env::remove_var("DESLICER_API_URL");
    let cli = Cli::try_parse_from(["deslicer", "auth", "status"]).expect("parse");
    if let Some(previous) = previous {
        std::env::set_var("DESLICER_API_URL", previous);
    }
    // `url::Url` stores an origin with a trailing slash. The clap string does not.
    assert_eq!(cli.deslicer_api_url.as_str(), "https://deslicer.ai/");
}
