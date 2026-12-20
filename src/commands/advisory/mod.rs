//! Security advisories (device session). Reads match the Fleet Advisories page.
//! Writes draft plans or update exposure status. They never approve or deploy.

use std::fs;
use std::path::PathBuf;

use clap::{Args as ClapArgs, Subcommand};
use serde_json::{json, Value};

use crate::cli::LogFormat;
use crate::commands::pipeline::map_cli_error;
use crate::commands::portal_api::{dry_run, print_value, PortalApiClient};
use crate::errors::CliError;
use crate::Ctx;

const PATH: &str = "api/cli/advisories";
const MISSING: &str = "this portal has no CLI advisories API (`/api/cli/advisories`).";

#[derive(Subcommand)]
pub enum AdvisoryCmd {
    /// Advisory exposure summary
    ///
    /// Examples:
    ///   deslicer advisory summary
    #[command(verbatim_doc_comment)]
    Summary,
    /// List advisory exposures
    ///
    /// Examples:
    ///   deslicer advisory list --limit 50
    #[command(verbatim_doc_comment)]
    List(ListArgs),
    /// Browse the advisory catalog
    ///
    /// Examples:
    ///   deslicer advisory catalog --query openssl
    #[command(verbatim_doc_comment)]
    Catalog(CatalogArgs),
    /// Show one advisory
    ///
    /// Examples:
    ///   deslicer advisory show --svd SVD-2024-001
    #[command(verbatim_doc_comment)]
    Show(ShowArgs),
    /// List advisories for one host
    ///
    /// Examples:
    ///   deslicer advisory host --host 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    Host(HostArgs),
    /// Update one exposure status (dry-run unless --yes)
    ///
    /// Examples:
    ///   deslicer advisory status --exposure 11111111-1111-4111-8111-111111111111 --status mitigated --reason "patched"
    #[command(verbatim_doc_comment)]
    Status(StatusArgs),
    /// Preview an advisory remediation target (read-only)
    ///
    /// Examples:
    ///   deslicer advisory remediate-preview --svd SVD-2024-001 --host 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    RemediatePreview(RemediateArgs),
    /// Draft an advisory remediation plan (dry-run unless --yes). Never deploys.
    ///
    /// Examples:
    ///   deslicer advisory remediate --svd SVD-2024-001 --host 11111111-1111-4111-8111-111111111111 --package-sha256 <64 hex> --preview-token <64 hex>
    #[command(verbatim_doc_comment)]
    Remediate(RemediateApplyArgs),
    /// Draft an advisory mitigation plan from a JSON file (dry-run unless --yes)
    ///
    /// Examples:
    ///   deslicer advisory mitigate --file mitigation.json
    #[command(verbatim_doc_comment)]
    Mitigate(MitigateArgs),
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
pub struct CatalogArgs {
    /// Catalog search text
    #[arg(long)]
    pub query: Option<String>,
    /// Page size
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
}

#[derive(ClapArgs)]
pub struct ShowArgs {
    /// Advisory SVD id
    #[arg(long)]
    pub svd: String,
}

#[derive(ClapArgs)]
pub struct HostArgs {
    /// Host UUID
    #[arg(long)]
    pub host: String,
}

#[derive(ClapArgs)]
pub struct StatusArgs {
    /// Exposure UUID
    #[arg(long)]
    pub exposure: String,
    /// New exposure status
    #[arg(long, value_parser = ["open", "mitigated", "accepted_risk"])]
    pub status: String,
    /// Required for mitigated and accepted_risk
    #[arg(long)]
    pub reason: Option<String>,
    /// Required for accepted_risk; must be in the future
    #[arg(long)]
    pub expires_at: Option<String>,
    /// Apply the status change. Without this flag, print a dry-run.
    #[arg(long)]
    pub yes: bool,
}

#[derive(ClapArgs)]
pub struct RemediateArgs {
    /// Advisory SVD id
    #[arg(long)]
    pub svd: String,
    /// Host UUID
    #[arg(long)]
    pub host: Option<String>,
    /// Inventory group UUID
    #[arg(long)]
    pub group: Option<String>,
}

#[derive(ClapArgs)]
pub struct RemediateApplyArgs {
    /// Advisory SVD id
    #[arg(long)]
    pub svd: String,
    /// Host UUID
    #[arg(long)]
    pub host: Option<String>,
    /// Inventory group UUID
    #[arg(long)]
    pub group: Option<String>,
    /// Package digest from remediate-preview
    #[arg(long = "package-sha256")]
    pub package_sha256: String,
    /// Preview token from remediate-preview
    #[arg(long = "preview-token")]
    pub preview_token: String,
    /// Create the pending remediation plan. Without this flag, print a dry-run.
    #[arg(long)]
    pub yes: bool,
}

#[derive(ClapArgs)]
pub struct MitigateArgs {
    /// JSON file with `changes` (and optional hostIds / targetInventoryGroups)
    #[arg(long)]
    pub file: PathBuf,
    /// Create the pending mitigation draft. Without this flag, print a dry-run.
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

async fn post(ctx: &Ctx, body: Value) -> i32 {
    let client = match PortalApiClient::from_ctx(ctx, MISSING) {
        Ok(client) => client,
        Err(err) => return map_cli_error(ctx.log_format, err),
    };
    match client.post(PATH, &body).await {
        Ok(value) => print_value(json_mode(ctx), &value),
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}

pub async fn dispatch(ctx: Ctx, cmd: AdvisoryCmd) -> i32 {
    match cmd {
        AdvisoryCmd::Summary => get(&ctx, vec![("action", "summary".into())]).await,
        AdvisoryCmd::List(args) => {
            get(
                &ctx,
                vec![
                    ("action", "exposures".into()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                ],
            )
            .await
        }
        AdvisoryCmd::Catalog(args) => {
            get(
                &ctx,
                vec![
                    ("action", "catalog".into()),
                    ("q", args.query.unwrap_or_default()),
                    ("limit", args.limit.to_string()),
                ],
            )
            .await
        }
        AdvisoryCmd::Show(args) => {
            get(&ctx, vec![("action", "show".into()), ("svd_id", args.svd)]).await
        }
        AdvisoryCmd::Host(args) => {
            get(
                &ctx,
                vec![("action", "host".into()), ("host_id", args.host)],
            )
            .await
        }
        AdvisoryCmd::Status(args) => {
            let payload = json!({
                "exposure_id": args.exposure,
                "status": args.status,
                "reason": args.reason,
                "expires_at": args.expires_at,
            });
            if !args.yes {
                return dry_run(json_mode(&ctx), "status", payload);
            }
            let mut body = payload;
            if let Some(obj) = body.as_object_mut() {
                obj.insert("action".into(), json!("status"));
                obj.insert("confirm".into(), json!(true));
            }
            post(&ctx, body).await
        }
        AdvisoryCmd::RemediatePreview(args) => {
            if args.host.is_none() && args.group.is_none() {
                return map_cli_error(
                    ctx.log_format,
                    CliError::InvalidInput("pass --host or --group".into()),
                );
            }
            post(
                &ctx,
                json!({
                    "action": "remediate_preview",
                    "svdId": args.svd,
                    "hostId": args.host,
                    "inventoryGroupId": args.group,
                }),
            )
            .await
        }
        AdvisoryCmd::Remediate(args) => {
            let payload = json!({
                "svdId": args.svd,
                "hostId": args.host,
                "inventoryGroupId": args.group,
                "expectedPackageSha256": args.package_sha256,
                "previewToken": args.preview_token,
            });
            if !args.yes {
                return dry_run(json_mode(&ctx), "remediate", payload);
            }
            let mut body = payload;
            if let Some(obj) = body.as_object_mut() {
                obj.insert("action".into(), json!("remediate"));
                obj.insert("confirm".into(), json!(true));
            }
            post(&ctx, body).await
        }
        AdvisoryCmd::Mitigate(args) => {
            let raw = match fs::read_to_string(&args.file) {
                Ok(raw) => raw,
                Err(err) => {
                    return map_cli_error(
                        ctx.log_format,
                        CliError::InvalidInput(format!("read --file: {err}")),
                    )
                }
            };
            let parsed: Value = match serde_json::from_str(&raw) {
                Ok(value) => value,
                Err(err) => {
                    return map_cli_error(
                        ctx.log_format,
                        CliError::InvalidInput(format!("--file must be JSON: {err}")),
                    )
                }
            };
            if !args.yes {
                return dry_run(json_mode(&ctx), "mitigate", parsed);
            }
            let mut body = parsed;
            if let Some(obj) = body.as_object_mut() {
                obj.insert("action".into(), json!("mitigate"));
                obj.insert("confirm".into(), json!(true));
            }
            post(&ctx, body).await
        }
    }
}
