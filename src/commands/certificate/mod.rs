//! Certificate inventory and deploy-plan drafts (device session).
//! Never issues certificates or deploys plans.

use clap::{Args as ClapArgs, Subcommand};
use serde_json::json;

use crate::cli::LogFormat;
use crate::commands::pipeline::map_cli_error;
use crate::commands::portal_api::{dry_run, print_value, PortalApiClient};
use crate::Ctx;

const PATH: &str = "api/cli/certificates";
const MISSING: &str = "this portal has no CLI certificates API (`/api/cli/certificates`).";

#[derive(Subcommand)]
pub enum CertificateCmd {
    /// List managed lifecycle certificates
    ///
    /// Examples:
    ///   deslicer certificate list --limit 50
    #[command(verbatim_doc_comment)]
    List(ListArgs),
    /// List observed PEM certificates
    ///
    /// Examples:
    ///   deslicer certificate observed
    #[command(verbatim_doc_comment)]
    Observed(ListArgs),
    /// List expiring certificates
    ///
    /// Examples:
    ///   deslicer certificate expiring
    #[command(verbatim_doc_comment)]
    Expiring(ListArgs),
    /// Show one managed certificate
    ///
    /// Examples:
    ///   deslicer certificate show --id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    Show(ShowArgs),
    /// Preview certificate deploy-plan change items (read-only)
    ///
    /// Examples:
    ///   deslicer certificate deploy-preview --id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    DeployPreview(ShowArgs),
    /// Draft a certificate deploy plan (dry-run unless --yes). Never deploys.
    ///
    /// Examples:
    ///   deslicer certificate deploy-plan --id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    DeployPlan(DeployPlanArgs),
}

#[derive(ClapArgs)]
pub struct ListArgs {
    /// Page size (1-100)
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
    /// Page offset
    #[arg(long, default_value_t = 0)]
    pub offset: u32,
}

#[derive(ClapArgs)]
pub struct ShowArgs {
    /// Certificate id
    #[arg(long)]
    pub id: String,
}

#[derive(ClapArgs)]
pub struct DeployPlanArgs {
    /// Certificate id
    #[arg(long)]
    pub id: String,
    /// Create the pending deploy plan. Without this flag, print a dry-run.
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

async fn post(ctx: &Ctx, body: serde_json::Value) -> i32 {
    let client = match PortalApiClient::from_ctx(ctx, MISSING) {
        Ok(client) => client,
        Err(err) => return map_cli_error(ctx.log_format, err),
    };
    match client.post(PATH, &body).await {
        Ok(value) => print_value(json_mode(ctx), &value),
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

pub async fn dispatch(ctx: Ctx, cmd: CertificateCmd) -> i32 {
    match cmd {
        CertificateCmd::List(args) => {
            get(
                &ctx,
                vec![
                    ("action", "list".into()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                ],
            )
            .await
        }
        CertificateCmd::Observed(args) => {
            get(
                &ctx,
                vec![
                    ("action", "observed".into()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                ],
            )
            .await
        }
        CertificateCmd::Expiring(args) => {
            get(
                &ctx,
                vec![
                    ("action", "expiring".into()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                ],
            )
            .await
        }
        CertificateCmd::Show(args) => {
            get(&ctx, vec![("action", "show".into()), ("id", args.id)]).await
        }
        CertificateCmd::DeployPreview(args) => {
            post(
                &ctx,
                json!({
                    "action": "deploy_preview",
                    "certificate_id": args.id,
                }),
            )
            .await
        }
        CertificateCmd::DeployPlan(args) => {
            let payload = json!({ "certificate_id": args.id });
            if !args.yes {
                return dry_run(json_mode(&ctx), "deploy_plan", payload);
            }
            post(
                &ctx,
                json!({
                    "action": "deploy_plan",
                    "certificate_id": args.id,
                    "confirm": true,
                }),
            )
            .await
        }
    }
}
