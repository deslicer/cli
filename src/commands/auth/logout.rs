use clap::Args as ClapArgs;
use serde_json::json;

use crate::commands::auth::format::print_output;
use crate::commands::pipeline::map_cli_error;
use crate::token_store::{CompositeTokenStore, TokenStore};
use crate::Ctx;

#[derive(ClapArgs)]
pub struct Args {}

pub async fn run(ctx: Ctx, _args: Args) -> i32 {
    // A live device code is not the keyring session. Drop it even when the
    // session clear fails, so logout cannot leave `pending-device.toml` behind.
    let _ = crate::pending_device::clear_pending_device_login();
    match CompositeTokenStore::default_store().and_then(|store| store.clear()) {
        Ok(()) => {
            print_output(
                ctx.log_format,
                &json!({
                    "ok": true,
                    "logged_out": true,
                    "cleared": "device_session",
                    "environment_credentials_unchanged": true,
                }),
                "Logged out device session\nEnvironment credentials are unchanged\n",
            );
            0
        }
        Err(err) => map_cli_error(ctx.log_format, err),
    }
}
