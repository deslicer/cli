//! Durable GDI Universal Forwarder file onboarding (device session).

use clap::{Args as ClapArgs, Subcommand, ValueEnum};
use serde_json::{json, Map, Value};

use crate::cli::LogFormat;
use crate::commands::pipeline::map_cli_error;
use crate::errors::CliError;
use crate::Ctx;

mod client;
mod http_errors;
mod output;

use client::GdiClient;
use output::{parse_run_id, print_command, print_value};

/// Example invocation for a GDI path, used when clap reports missing flags.
pub fn missing_flag_example(clap_message: &str) -> Option<&'static str> {
    const EXAMPLES: &[(&str, &str)] = &[
        (
            "gdi pilot start",
            "deslicer gdi pilot start --run-id 44444444-4444-4444-8444-444444444444",
        ),
        (
            "gdi pilot status",
            "deslicer gdi pilot status --run-id 44444444-4444-4444-8444-444444444444",
        ),
        (
            "gdi start",
            "deslicer gdi start --environment lab --index pilot --sourcetype lab:login --path /var/log/login.log --server-class linux-canary --parser indexer --revision 1",
        ),
        (
            "gdi status",
            "deslicer gdi status --run-id 44444444-4444-4444-8444-444444444444",
        ),
        (
            "gdi resume",
            "deslicer gdi resume --run-id 44444444-4444-4444-8444-444444444444 --client uf-a --client uf-b",
        ),
        (
            "gdi discover",
            "deslicer gdi discover --run-id 44444444-4444-4444-8444-444444444444 --query \"apache web server\"",
        ),
        (
            "gdi rehearse",
            "deslicer gdi rehearse --run-id 44444444-4444-4444-8444-444444444444",
        ),
    ];
    EXAMPLES
        .iter()
        .find(|(path, _)| clap_message.contains(path))
        .map(|(_, example)| *example)
}

pub const GDI_EXAMPLES: &str = concat!(
    "Examples:\n",
    "  deslicer gdi inspect\n",
    "  deslicer gdi list --limit 20\n",
    "  deslicer gdi start --environment lab --index pilot --sourcetype lab:login \\\n",
    "    --path /var/log/login.log --server-class linux-canary --parser indexer --revision 1\n",
    "  deslicer gdi status --run-id <run-id>\n",
    "  deslicer gdi resume --run-id <run-id> --client uf-a --client uf-b\n",
    "  deslicer gdi discover --run-id <run-id> --query \"apache web server\"\n",
    "  deslicer gdi rehearse --run-id <run-id>\n",
    "  deslicer gdi pilot start --run-id <run-id>\n",
    "  deslicer gdi pilot status --run-id <run-id>\n",
);

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum ParserArg {
    Indexer,
    #[value(alias = "heavy_forwarder")]
    HeavyForwarder,
}

impl ParserArg {
    fn as_str(self) -> &'static str {
        match self {
            Self::Indexer => "indexer",
            Self::HeavyForwarder => "heavy_forwarder",
        }
    }
}

#[derive(Subcommand)]
#[command(after_help = GDI_EXAMPLES, verbatim_doc_comment)]
pub enum GdiCmd {
    /// Show required intake fields, follow-up actions, and whether the local pilot is advertised
    ///
    /// Examples:
    ///   deslicer gdi inspect
    #[command(verbatim_doc_comment)]
    Inspect,
    /// List this session's GDI intake runs so agents can rediscover run ids
    ///
    /// Examples:
    ///   deslicer gdi list --limit 20
    ///   deslicer gdi list --limit 20 --cursor 20
    #[command(verbatim_doc_comment)]
    List(ListArgs),
    /// Start or attach to a durable file-onboarding intake
    ///
    /// Examples:
    ///   deslicer gdi start --environment lab --index pilot --sourcetype lab:login --path /var/log/login.log --server-class linux-canary --parser indexer --revision 1
    #[command(verbatim_doc_comment)]
    Start(StartArgs),
    /// Read one intake run, generation, and receipts
    ///
    /// Examples:
    ///   deslicer gdi status --run-id 44444444-4444-4444-8444-444444444444
    #[command(verbatim_doc_comment)]
    Status(RunIdArgs),
    /// Attach client IDs to a waiting intake, or recover an interrupted run
    ///
    /// Examples:
    ///   deslicer gdi resume --run-id 44444444-4444-4444-8444-444444444444 --client uf-a --client uf-b
    #[command(verbatim_doc_comment)]
    Resume(ResumeArgs),
    /// Look up a public add-on for a ready intake (stores one decision per generation)
    ///
    /// Examples:
    ///   deslicer gdi discover --run-id 44444444-4444-4444-8444-444444444444 --query "apache web server"
    #[command(verbatim_doc_comment)]
    Discover(DiscoverArgs),
    /// Run the labeled synthetic login rehearsal for a ready intake
    ///
    /// Examples:
    ///   deslicer gdi rehearse --run-id 44444444-4444-4444-8444-444444444444
    #[command(verbatim_doc_comment)]
    Rehearse(RehearseArgs),
    /// Local synthetic pilot worker
    #[command(subcommand)]
    Pilot(PilotCmd),
}

#[derive(Subcommand)]
#[command(
    after_help = "Examples:\n  deslicer gdi pilot start --run-id <run-id>\n  deslicer gdi pilot status --run-id <run-id>\n",
    verbatim_doc_comment
)]
pub enum PilotCmd {
    /// Start or attach to the local synthetic pilot for a ready two-client intake
    ///
    /// Examples:
    ///   deslicer gdi pilot start --run-id 44444444-4444-4444-8444-444444444444
    #[command(verbatim_doc_comment)]
    Start(PilotStartArgs),
    /// Read the local synthetic pilot status and review path
    ///
    /// Examples:
    ///   deslicer gdi pilot status --run-id 44444444-4444-4444-8444-444444444444
    #[command(verbatim_doc_comment)]
    Status(RunIdArgs),
}

#[derive(ClapArgs)]
pub struct ListArgs {
    /// Max items to return in one page (1-100). Default 20.
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=100))]
    pub limit: Option<u32>,
    /// Opaque continuation cursor from a previous page's `next_cursor`
    #[arg(long)]
    pub cursor: Option<String>,
}

#[derive(ClapArgs)]
pub struct StartArgs {
    /// Environment name for this dataset
    #[arg(long)]
    pub environment: String,
    /// Destination index
    #[arg(long)]
    pub index: String,
    /// Sourcetype for the monitored file
    #[arg(long)]
    pub sourcetype: String,
    /// Absolute monitored file path. Never pass event samples.
    #[arg(long)]
    pub path: String,
    /// Server class for the intake
    #[arg(long = "server-class")]
    pub server_class: String,
    /// Parser placement
    #[arg(long, value_enum)]
    pub parser: ParserArg,
    /// Dataset revision. Use 1 on first start; bump it for a new target set.
    #[arg(long)]
    pub revision: u32,
    /// Exact deployment-client ID. Repeat for each client. Omit when unknown.
    #[arg(long = "client")]
    pub clients: Vec<String>,
}

#[derive(ClapArgs)]
pub struct RunIdArgs {
    /// Intake run UUID from `gdi start` or `gdi list`
    #[arg(long = "run-id")]
    pub run_id: String,
}

#[derive(ClapArgs)]
pub struct ResumeArgs {
    /// Intake run UUID
    #[arg(long = "run-id")]
    pub run_id: String,
    /// Exact deployment-client ID. Repeat for each client.
    #[arg(long = "client", required = true)]
    pub clients: Vec<String>,
}

#[derive(ClapArgs)]
pub struct DiscoverArgs {
    /// Intake run UUID
    #[arg(long = "run-id")]
    pub run_id: String,
    /// Public catalog product term, or `custom`
    #[arg(long)]
    pub query: String,
    /// Allow public Splunkbase fallback. Requires an explicit human request.
    #[arg(long = "allow-splunkbase", default_value_t = false)]
    pub allow_splunkbase: bool,
    /// Pin a Registry artifact UUID. Requires --pin-version.
    #[arg(long = "pin-artifact")]
    pub pin_artifact: Option<String>,
    /// Pin a numeric release version. Requires --pin-artifact.
    #[arg(long = "pin-version")]
    pub pin_version: Option<String>,
}

#[derive(ClapArgs)]
pub struct RehearseArgs {
    /// Intake run UUID
    #[arg(long = "run-id")]
    pub run_id: String,
    /// Optional named synthetic scenario from `gdi inspect`
    #[arg(long)]
    pub scenario: Option<String>,
}

#[derive(ClapArgs)]
pub struct PilotStartArgs {
    /// Intake run UUID
    #[arg(long = "run-id")]
    pub run_id: String,
    /// Optional max lag in seconds for the synthetic review (0-300)
    #[arg(long = "max-lag")]
    pub max_lag: Option<u32>,
}

pub async fn dispatch(ctx: Ctx, cmd: GdiCmd) -> i32 {
    match cmd {
        GdiCmd::Inspect => print_command(ctx, json!({ "action": "inspect" })).await,
        GdiCmd::List(args) => list(ctx, args).await,
        GdiCmd::Start(args) => start(ctx, args).await,
        GdiCmd::Status(args) => status(ctx, args, "status").await,
        GdiCmd::Resume(args) => resume(ctx, args).await,
        GdiCmd::Discover(args) => discover(ctx, args).await,
        GdiCmd::Rehearse(args) => rehearse(ctx, args).await,
        GdiCmd::Pilot(PilotCmd::Start(args)) => pilot_start(ctx, args).await,
        GdiCmd::Pilot(PilotCmd::Status(args)) => status(ctx, args, "pilot_status").await,
    }
}

async fn list(ctx: Ctx, args: ListArgs) -> i32 {
    match list_inner(&ctx, args).await {
        Ok(code) => code,
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

async fn list_inner(ctx: &Ctx, args: ListArgs) -> Result<i32, CliError> {
    let client = GdiClient::from_ctx(ctx)?;
    let page = client
        .list(args.limit.or(Some(20)), args.cursor.as_deref())
        .await?;
    match ctx.log_format {
        LogFormat::Json => print_value(ctx.log_format, &page)?,
        LogFormat::Human => {
            let items = page
                .get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if items.is_empty() {
                println!("No GDI runs. Start one with `deslicer gdi start`.");
            } else {
                println!("RUN ID  PHASE  ENV  INDEX  SOURCETYPE");
                for item in items {
                    println!(
                        "{}  {}  {}  {}  {}",
                        item.get("runId").and_then(Value::as_str).unwrap_or("-"),
                        item.get("phase").and_then(Value::as_str).unwrap_or("-"),
                        item.get("environment")
                            .and_then(Value::as_str)
                            .unwrap_or("-"),
                        item.get("index").and_then(Value::as_str).unwrap_or("-"),
                        item.get("sourcetype")
                            .and_then(Value::as_str)
                            .unwrap_or("-"),
                    );
                }
                if let Some(cursor) = page.get("next_cursor").and_then(Value::as_str) {
                    println!("next_cursor: {cursor}");
                    println!("More runs: deslicer gdi list --cursor {cursor}");
                }
            }
        }
    }
    Ok(0)
}

async fn start(ctx: Ctx, args: StartArgs) -> i32 {
    let mut dataset = Map::new();
    dataset.insert("environment".into(), json!(args.environment));
    dataset.insert("index".into(), json!(args.index));
    dataset.insert("sourcetype".into(), json!(args.sourcetype));
    dataset.insert("path".into(), json!(args.path));
    dataset.insert("serverClass".into(), json!(args.server_class));
    dataset.insert("parser".into(), json!(args.parser.as_str()));
    dataset.insert("revision".into(), json!(args.revision));
    let mut body = json!({ "action": "start", "dataset": dataset });
    if !args.clients.is_empty() {
        body["clients"] = json!(args.clients);
    }
    print_command(ctx, body).await
}

async fn status(ctx: Ctx, args: RunIdArgs, action: &str) -> i32 {
    match parse_run_id(&args.run_id) {
        Ok(run_id) => print_command(ctx, json!({ "action": action, "runId": run_id })).await,
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

async fn resume(ctx: Ctx, args: ResumeArgs) -> i32 {
    match parse_run_id(&args.run_id) {
        Ok(run_id) => {
            print_command(
                ctx,
                json!({ "action": "resume", "runId": run_id, "clients": args.clients }),
            )
            .await
        }
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

async fn discover(ctx: Ctx, args: DiscoverArgs) -> i32 {
    match discover_body(args) {
        Ok(body) => print_command(ctx, body).await,
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

fn discover_body(args: DiscoverArgs) -> Result<Value, CliError> {
    let run_id = parse_run_id(&args.run_id)?;
    let mut discovery = json!({
        "query": args.query,
        "allowSplunkbase": args.allow_splunkbase,
    });
    match (args.pin_artifact, args.pin_version) {
        (Some(artifact), Some(version)) => {
            uuid::Uuid::parse_str(artifact.trim())
                .map_err(|_| CliError::InvalidInput("pin artifact must be a UUID.".into()))?;
            discovery["pin"] = json!({
                "artifactUid": artifact.trim(),
                "version": version,
            });
        }
        (None, None) => {}
        _ => {
            return Err(CliError::InvalidInput(
                "Pass --pin-artifact and --pin-version together.\n  deslicer gdi discover --run-id <run-id> --query custom --pin-artifact <uuid> --pin-version 1.0.0".into(),
            ));
        }
    }
    Ok(json!({
        "action": "discover",
        "runId": run_id,
        "discovery": discovery,
    }))
}

async fn rehearse(ctx: Ctx, args: RehearseArgs) -> i32 {
    match parse_run_id(&args.run_id) {
        Ok(run_id) => {
            let mut body = json!({ "action": "rehearse", "runId": run_id });
            if let Some(scenario) = args.scenario {
                body["scenario"] = json!(scenario);
            }
            print_command(ctx, body).await
        }
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

async fn pilot_start(ctx: Ctx, args: PilotStartArgs) -> i32 {
    match parse_run_id(&args.run_id) {
        Ok(run_id) => {
            let mut body = json!({ "action": "pilot_start", "runId": run_id });
            if let Some(max_lag) = args.max_lag {
                if max_lag > 300 {
                    return map_cli_error(
                        ctx.log_format,
                        CliError::InvalidInput("--max-lag must be 0-300.".into()),
                    );
                }
                body["pilotOptions"] = json!({ "maxLag": max_lag });
            }
            print_command(ctx, body).await
        }
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    use crate::cli::{Cli, Command};

    #[test]
    fn parses_gdi_start() {
        let cli = Cli::try_parse_from([
            "deslicer",
            "gdi",
            "start",
            "--environment",
            "lab",
            "--index",
            "pilot",
            "--sourcetype",
            "lab:login",
            "--path",
            "/var/log/login.log",
            "--server-class",
            "linux-canary",
            "--parser",
            "indexer",
            "--revision",
            "1",
        ])
        .expect("parse");
        match cli.command {
            Command::Gdi(GdiCmd::Start(args)) => {
                assert_eq!(args.environment, "lab");
                assert_eq!(args.revision, 1);
                assert_eq!(args.parser.as_str(), "indexer");
            }
            _ => panic!("unexpected command"),
        }
    }

    #[test]
    fn parser_accepts_heavy_forwarder_alias() {
        let cli = Cli::try_parse_from([
            "deslicer",
            "gdi",
            "start",
            "--environment",
            "lab",
            "--index",
            "pilot",
            "--sourcetype",
            "lab:login",
            "--path",
            "/var/log/login.log",
            "--server-class",
            "linux-canary",
            "--parser",
            "heavy_forwarder",
            "--revision",
            "1",
        ])
        .expect("parse");
        match cli.command {
            Command::Gdi(GdiCmd::Start(args)) => {
                assert_eq!(args.parser.as_str(), "heavy_forwarder");
            }
            _ => panic!("unexpected command"),
        }
    }

    #[test]
    fn missing_start_flags_have_an_example() {
        let Err(err) = Cli::try_parse_from(["deslicer", "gdi", "start"]) else {
            panic!("expected missing flags");
        };
        let example = missing_flag_example(&err.to_string()).expect("example");
        assert!(example.contains("gdi start --environment"), "{example}");
    }

    #[test]
    fn pin_flags_must_be_paired() {
        let err = discover_body(DiscoverArgs {
            run_id: "44444444-4444-4444-8444-444444444444".into(),
            query: "custom".into(),
            allow_splunkbase: false,
            pin_artifact: Some("55555555-5555-4555-8555-555555555555".into()),
            pin_version: None,
        })
        .unwrap_err();
        assert!(matches!(err, CliError::InvalidInput(_)));
    }
}
