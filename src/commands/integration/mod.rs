//! Tenant integration management (device session).
//! Enable, disable, and add stay dry-run unless `--yes`. Secrets stay in the UI.

use clap::{Args as ClapArgs, Subcommand};
use serde_json::json;

use crate::cli::LogFormat;
use crate::commands::pipeline::map_cli_error;
use crate::commands::portal_api::{dry_run, print_value, PortalApiClient};
use crate::Ctx;

const PATH: &str = "api/cli/integrations";
const MISSING: &str = "this portal has no CLI integrations API (`/api/cli/integrations`).";

#[derive(Subcommand)]
pub enum IntegrationCmd {
    /// List configured integrations
    ///
    /// Examples:
    ///   deslicer integration list --limit 50
    #[command(verbatim_doc_comment)]
    List(ListArgs),
    /// Show one integration
    ///
    /// Examples:
    ///   deslicer integration show --id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    Show(IdArgs),
    /// List cached tools for one integration
    ///
    /// Examples:
    ///   deslicer integration tools --id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    Tools(ToolsArgs),
    /// List available integration templates
    ///
    /// Examples:
    ///   deslicer integration templates --query splunk
    #[command(verbatim_doc_comment)]
    Templates(TemplateListArgs),
    /// Check that a saved integration can connect
    ///
    /// Examples:
    ///   deslicer integration validate --id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    Validate(IdArgs),
    /// Show GDI-required integration coverage
    ///
    /// Examples:
    ///   deslicer integration gdi
    #[command(verbatim_doc_comment)]
    Gdi,
    /// Enable an integration (dry-run unless --yes)
    ///
    /// Examples:
    ///   deslicer integration enable --id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    Enable(WriteIdArgs),
    /// Disable an integration (dry-run unless --yes)
    ///
    /// Examples:
    ///   deslicer integration disable --id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    Disable(WriteIdArgs),
    /// Add an integration (dry-run unless --yes). Secret and OAuth setup stay in the UI.
    ///
    /// Examples:
    ///   deslicer integration add --template deslicer-registry-splunkbase --name "App Registry"
    #[command(verbatim_doc_comment)]
    Add(AddArgs),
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
pub struct TemplateListArgs {
    /// Template search text
    #[arg(long)]
    pub query: Option<String>,
    /// Page size (1-100)
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
    /// Page offset
    #[arg(long, default_value_t = 0)]
    pub offset: u32,
}

#[derive(ClapArgs)]
pub struct IdArgs {
    /// Integration config UUID
    #[arg(long)]
    pub id: String,
}

#[derive(ClapArgs)]
pub struct ToolsArgs {
    /// Integration config UUID
    #[arg(long)]
    pub id: String,
    /// Page size (1-200)
    #[arg(long, default_value_t = 100)]
    pub limit: u32,
}

#[derive(ClapArgs)]
pub struct WriteIdArgs {
    /// Integration config UUID
    #[arg(long)]
    pub id: String,
    /// Apply the write. Without this flag, print a dry-run.
    #[arg(long)]
    pub yes: bool,
}

#[derive(ClapArgs)]
pub struct AddArgs {
    /// Tool template id
    #[arg(long)]
    pub template: String,
    /// Display name
    #[arg(long)]
    pub name: Option<String>,
    /// Create the integration when the template needs no secrets. Without this flag, print a dry-run.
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

pub async fn dispatch(ctx: Ctx, cmd: IntegrationCmd) -> i32 {
    match cmd {
        IntegrationCmd::List(args) => {
            get(
                &ctx,
                vec![
                    ("action", "list".into()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                    ("include_inactive", "true".into()),
                ],
            )
            .await
        }
        IntegrationCmd::Show(args) => {
            get(&ctx, vec![("action", "show".into()), ("id", args.id)]).await
        }
        IntegrationCmd::Tools(args) => {
            get(
                &ctx,
                vec![
                    ("action", "tools".into()),
                    ("id", args.id),
                    ("limit", args.limit.to_string()),
                ],
            )
            .await
        }
        IntegrationCmd::Templates(args) => {
            get(
                &ctx,
                vec![
                    ("action", "templates".into()),
                    ("q", args.query.unwrap_or_default()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                ],
            )
            .await
        }
        IntegrationCmd::Validate(args) => {
            get(&ctx, vec![("action", "validate".into()), ("id", args.id)]).await
        }
        IntegrationCmd::Gdi => get(&ctx, vec![("action", "gdi".into())]).await,
        IntegrationCmd::Enable(args) => write_id(&ctx, "enable", args).await,
        IntegrationCmd::Disable(args) => write_id(&ctx, "disable", args).await,
        IntegrationCmd::Add(args) => {
            let payload = json!({
                "template_id": args.template,
                "name": args.name,
            });
            if !args.yes {
                return dry_run(json_mode(&ctx), "add", payload);
            }
            post(
                &ctx,
                json!({
                    "action": "add",
                    "template_id": args.template,
                    "name": args.name,
                    "confirm": true,
                }),
            )
            .await
        }
    }
}

async fn write_id(ctx: &Ctx, action: &str, args: WriteIdArgs) -> i32 {
    let payload = json!({ "id": args.id });
    if !args.yes {
        return dry_run(json_mode(ctx), action, payload);
    }
    post(
        ctx,
        json!({
            "action": action,
            "id": args.id,
            "confirm": true,
        }),
    )
    .await
}
