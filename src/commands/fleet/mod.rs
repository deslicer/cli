//! Fleet apps, hosts, registry, Git sources, updates, and drift (device session).

mod hosts;

use clap::{Args as ClapArgs, Subcommand};
use serde_json::json;

use crate::cli::LogFormat;
use crate::commands::pipeline::map_cli_error;
use crate::commands::portal_api::{dry_run, print_value, PortalApiClient};
use crate::Ctx;

const PATH: &str = "api/cli/fleet";
const MISSING: &str = "this portal has no CLI fleet API (`/api/cli/fleet`).";

#[derive(Subcommand)]
pub enum FleetCmd {
    /// Fleet Splunk apps
    #[command(subcommand)]
    Apps(AppsCmd),
    /// Enrolled fleet hosts, status badges, storage samples, and SHC members
    #[command(subcommand)]
    Hosts(hosts::HostsCmd),
}

#[derive(Subcommand)]
pub enum AppsCmd {
    /// List observed fleet apps
    ///
    /// Examples:
    ///   deslicer fleet apps list --limit 50
    #[command(verbatim_doc_comment)]
    List(ListArgs),
    /// Search the App Registry catalog
    #[command(subcommand)]
    Registry(RegistryCmd),
    /// List GitHub app sources
    #[command(subcommand)]
    Git(GitCmd),
    /// List registry-bound apps and pins
    ///
    /// Examples:
    ///   deslicer fleet apps updates
    #[command(verbatim_doc_comment)]
    Updates,
    /// List app drift findings
    ///
    /// Examples:
    ///   deslicer fleet apps drift
    #[command(verbatim_doc_comment)]
    Drift,
    /// Draft a registry install plan (dry-run unless --yes). Never approves or deploys.
    ///
    /// Examples:
    ///   deslicer fleet apps install --group 11111111-1111-4111-8111-111111111111 --app Splunk_TA_nix --artifact splunk-ta-nix --scope apps --version 8.0.0
    #[command(verbatim_doc_comment)]
    Install(InstallArgs),
}

#[derive(Subcommand)]
pub enum RegistryCmd {
    /// Search registry apps
    ///
    /// Examples:
    ///   deslicer fleet apps registry list --query nix --limit 20
    #[command(verbatim_doc_comment)]
    List(RegistryListArgs),
}

#[derive(Subcommand)]
pub enum GitCmd {
    /// List GitHub installations linked to this tenant
    ///
    /// Examples:
    ///   deslicer fleet apps git list
    #[command(verbatim_doc_comment)]
    List,
    /// List repositories for one GitHub installation
    ///
    /// Examples:
    ///   deslicer fleet apps git repos --installation 42
    #[command(verbatim_doc_comment)]
    Repos(GitReposArgs),
}

#[derive(ClapArgs)]
pub struct ListArgs {
    /// Page size (1-200)
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
    /// Page offset
    #[arg(long, default_value_t = 0)]
    pub offset: u32,
    /// Filter to one host UUID
    #[arg(long)]
    pub host_id: Option<String>,
}

#[derive(ClapArgs)]
pub struct RegistryListArgs {
    /// Catalog search text
    #[arg(long)]
    pub query: Option<String>,
    /// Page size (1-50)
    #[arg(long, default_value_t = 20)]
    pub limit: u32,
    /// Page offset
    #[arg(long, default_value_t = 0)]
    pub offset: u32,
}

#[derive(ClapArgs)]
pub struct GitReposArgs {
    /// GitHub installation id
    #[arg(long)]
    pub installation: u64,
}

#[derive(ClapArgs)]
pub struct InstallArgs {
    /// Inventory group UUID
    #[arg(long)]
    pub group: String,
    /// App folder name
    #[arg(long)]
    pub app: String,
    /// Registry artifact app id
    #[arg(long)]
    pub artifact: String,
    /// Install scope
    #[arg(long, value_parser = ["apps", "deployment-apps", "manager-apps", "shcluster/apps"])]
    pub scope: String,
    /// Registry version
    #[arg(long)]
    pub version: String,
    /// Create the pending install plan. Without this flag, print a dry-run.
    #[arg(long)]
    pub yes: bool,
}

fn json_mode(ctx: &Ctx) -> bool {
    ctx.log_format == LogFormat::Json
}

async fn get(ctx: &Ctx, query: Vec<(&str, String)>) -> i32 {
    let client = match PortalApiClient::from_ctx(ctx, MISSING) {
        Ok(client) => client,
        Err(err) => return map_cli_error(ctx.log_format, err),
    };
    match client.get(PATH, &query).await {
        Ok(value) => print_value(json_mode(ctx), &value),
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

pub async fn dispatch(ctx: Ctx, cmd: FleetCmd) -> i32 {
    match cmd {
        FleetCmd::Hosts(hosts_cmd) => hosts::dispatch(ctx, hosts_cmd).await,
        FleetCmd::Apps(AppsCmd::List(args)) => {
            get(
                &ctx,
                vec![
                    ("action", "apps".into()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                    ("host_id", args.host_id.unwrap_or_default()),
                ],
            )
            .await
        }
        FleetCmd::Apps(AppsCmd::Registry(RegistryCmd::List(args))) => {
            get(
                &ctx,
                vec![
                    ("action", "registry".into()),
                    ("q", args.query.unwrap_or_default()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                ],
            )
            .await
        }
        FleetCmd::Apps(AppsCmd::Git(GitCmd::List)) => {
            get(&ctx, vec![("action", "git".into())]).await
        }
        FleetCmd::Apps(AppsCmd::Git(GitCmd::Repos(args))) => {
            get(
                &ctx,
                vec![
                    ("action", "git_repos".into()),
                    ("installation_id", args.installation.to_string()),
                ],
            )
            .await
        }
        FleetCmd::Apps(AppsCmd::Updates) => get(&ctx, vec![("action", "updates".into())]).await,
        FleetCmd::Apps(AppsCmd::Drift) => get(&ctx, vec![("action", "drift".into())]).await,
        FleetCmd::Apps(AppsCmd::Install(args)) => {
            let payload = json!({
                "inventory_group_id": args.group,
                "app_name": args.app,
                "artifact_app_id": args.artifact,
                "scope": args.scope,
                "version": args.version,
            });
            if !args.yes {
                return dry_run(json_mode(&ctx), "install", payload);
            }
            let client = match PortalApiClient::from_ctx(&ctx, MISSING) {
                Ok(client) => client,
                Err(err) => return map_cli_error(ctx.log_format, err),
            };
            let mut body = payload;
            if let Some(obj) = body.as_object_mut() {
                obj.insert("action".into(), json!("install"));
                obj.insert("confirm".into(), json!(true));
            }
            match client.post(PATH, &body).await {
                Ok(value) => print_value(json_mode(&ctx), &value),
                Err(err) => map_cli_error(ctx.log_format, err),
            }
        }
    }
}
