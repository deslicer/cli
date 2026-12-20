//! Fleet host list, show, status, and SHC member table (device session).

use clap::{Args as ClapArgs, Subcommand};

use crate::cli::LogFormat;
use crate::commands::pipeline::map_cli_error;
use crate::commands::portal_api::{print_value, PortalApiClient};
use crate::Ctx;

const PATH: &str = "api/cli/fleet";
const MISSING: &str = "this portal has no CLI fleet API (`/api/cli/fleet`).";

#[derive(Subcommand)]
pub enum HostsCmd {
    /// List enrolled fleet hosts with status badges and storage sample time
    ///
    /// Examples:
    ///   deslicer fleet hosts list --limit 50
    #[command(verbatim_doc_comment)]
    List(ListArgs),
    /// Show one fleet host, including storage sample time
    ///
    /// Examples:
    ///   deslicer fleet hosts show --host-id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    Show(HostIdArgs),
    /// Read one host operational status
    ///
    /// Examples:
    ///   deslicer fleet hosts status --host-id 11111111-1111-4111-8111-111111111111
    #[command(verbatim_doc_comment)]
    Status(HostIdArgs),
    /// List SHC members and captain observations
    ///
    /// Examples:
    ///   deslicer fleet hosts shc --limit 50
    #[command(verbatim_doc_comment)]
    Shc(ListArgs),
}

#[derive(ClapArgs)]
pub struct ListArgs {
    /// Page size (1-100 for hosts, 1-50 for SHC members)
    #[arg(long, default_value_t = 50)]
    pub limit: u32,
    /// Page offset
    #[arg(long, default_value_t = 0)]
    pub offset: u32,
}

#[derive(ClapArgs)]
pub struct HostIdArgs {
    /// Observer host UUID from `fleet hosts list`
    #[arg(long)]
    pub host_id: String,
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

pub async fn dispatch(ctx: Ctx, cmd: HostsCmd) -> i32 {
    match cmd {
        HostsCmd::List(args) => {
            get(
                &ctx,
                vec![
                    ("action", "hosts".into()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                ],
            )
            .await
        }
        HostsCmd::Show(args) => {
            get(
                &ctx,
                vec![("action", "host".into()), ("host_id", args.host_id)],
            )
            .await
        }
        HostsCmd::Status(args) => {
            get(
                &ctx,
                vec![("action", "host_status".into()), ("host_id", args.host_id)],
            )
            .await
        }
        HostsCmd::Shc(args) => {
            get(
                &ctx,
                vec![
                    ("action", "shc_members".into()),
                    ("limit", args.limit.to_string()),
                    ("offset", args.offset.to_string()),
                ],
            )
            .await
        }
    }
}
