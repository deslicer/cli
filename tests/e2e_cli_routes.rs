//! End-to-end CLI route matrix.
//!
//! Every schema command is checked for `--help`. Device-session reads without a
//! session must exit 4. Dry-run writes with `--yes` omitted must exit 0.
//! Live portal reads run only when `DESLICER_LIVE_ROUTE_MATRIX=1`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

use serde_json::{json, Value};

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn cli_bin() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_deslicer"));
    let home = tempfile::tempdir().expect("temp home").keep();
    cmd.env("HOME", &home)
        .env("DESLICER_TOKEN_STORE", "memory")
        .env_remove("DESLICER_API_TOKEN")
        .env_remove("DESLICER_DEV_TOKEN")
        .env_remove("DESLICER_CONFIG_DIR")
        .env_remove("DESLICER_OUTPUT")
        .env_remove("CI")
        .env_remove("GITHUB_ACTIONS");
    cmd
}

fn schema_commands() -> Vec<Value> {
    let output = cli_bin().args(["schema"]).output().expect("schema");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let doc: Value = serde_json::from_slice(&output.stdout).expect("schema json");
    doc["commands"].as_array().cloned().expect("commands")
}

fn record(results: &mut Vec<Value>, path: &str, check: &str, ok: bool, detail: &str) {
    results.push(json!({
        "path": path,
        "check": check,
        "ok": ok,
        "detail": detail,
    }));
}

fn write_report(results: &[Value]) {
    let pass = results.iter().filter(|r| r["ok"] == true).count();
    let fail = results.len() - pass;
    let report = json!({
        "pass": pass,
        "fail": fail,
        "results": results,
    });
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(
        dir.join("cli-route-matrix.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    );
}

const DEVICE_READS: &[&[&str]] = &[
    &["gdi", "inspect"],
    &["gdi", "list"],
    &["fleet", "apps", "list"],
    &["fleet", "hosts", "list"],
    &["advisory", "summary"],
    &["certificate", "list"],
    &["integration", "list"],
    &["integration", "templates"],
    &["integration", "gdi"],
];

const DRY_RUN_WRITES: &[&[&str]] = &[
    &[
        "fleet",
        "apps",
        "install",
        "--group",
        "11111111-1111-4111-8111-111111111111",
        "--app",
        "Splunk_TA_nix",
        "--artifact",
        "splunk-ta-nix",
        "--scope",
        "apps",
        "--version",
        "8.0.0",
    ],
    &[
        "certificate",
        "deploy-plan",
        "--id",
        "11111111-1111-4111-8111-111111111111",
    ],
    &[
        "integration",
        "enable",
        "--id",
        "11111111-1111-4111-8111-111111111111",
    ],
    &[
        "integration",
        "disable",
        "--id",
        "11111111-1111-4111-8111-111111111111",
    ],
    &[
        "integration",
        "add",
        "--template",
        "deslicer-registry-splunkbase",
    ],
    &[
        "advisory",
        "status",
        "--exposure",
        "11111111-1111-4111-8111-111111111111",
        "--status",
        "mitigated",
        "--reason",
        "patched",
    ],
];

#[test]
fn cli_route_matrix_help_auth_and_dry_run() {
    let _guard = env_lock();
    let mut results = Vec::new();
    let commands = schema_commands();
    assert!(
        commands.iter().any(|c| c["path"] == "integration list"),
        "schema missing integration list"
    );

    for command in &commands {
        let path = command["path"].as_str().unwrap_or("");
        if path.is_empty() {
            continue;
        }
        let mut args: Vec<&str> = path.split_whitespace().collect();
        args.push("--help");
        let output = cli_bin().args(&args).output().expect("help");
        let ok = output.status.code() == Some(0);
        record(
            &mut results,
            path,
            "help",
            ok,
            &format!("exit {:?}", output.status.code()),
        );
        assert!(ok, "{path} --help failed: {output:?}");
    }

    for argv in DEVICE_READS {
        let path = argv.join(" ");
        let output = cli_bin()
            .args(["--output", "json", "--no-input"])
            .args(*argv)
            .output()
            .expect("read");
        let ok = output.status.code() == Some(4);
        record(
            &mut results,
            &path,
            "unauth_exit_4",
            ok,
            &format!("exit {:?}", output.status.code()),
        );
        assert!(ok, "{path} expected exit 4, got {output:?}");
    }

    for argv in DRY_RUN_WRITES {
        let path = argv[..argv.len().min(3)].join(" ");
        let output = cli_bin()
            .args(["--output", "json", "--no-input"])
            .args(*argv)
            .output()
            .expect("dry-run");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let ok = output.status.code() == Some(0) && stdout.contains("dry_run");
        record(
            &mut results,
            &path,
            "dry_run",
            ok,
            &format!("exit {:?}", output.status.code()),
        );
        assert!(ok, "{path} dry-run failed: {stdout}");
    }

    if std::env::var("DESLICER_LIVE_ROUTE_MATRIX").ok().as_deref() == Some("1") {
        live_reads(&mut results);
    }

    write_report(&results);
    let fail = results.iter().filter(|r| r["ok"] != true).count();
    assert_eq!(fail, 0, "route matrix failures: {fail}");
}

fn live_reads(results: &mut Vec<Value>) {
    let api = std::env::var("DESLICER_API_URL").unwrap_or_else(|_| "http://127.0.0.1:13005".into());
    let live: &[&[&str]] = &[
        &["gdi", "inspect"],
        &["gdi", "list", "--limit", "5"],
        &["fleet", "apps", "list", "--limit", "5"],
        &["advisory", "summary"],
        &["certificate", "list", "--limit", "5"],
        &["integration", "list", "--limit", "5"],
        &["integration", "templates", "--limit", "5"],
        &["integration", "gdi"],
        &["upgrade", "readiness", "--help"],
    ];
    for argv in live {
        let path = argv.join(" ");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_deslicer"));
        let output = cmd
            .args(["--output", "json", "--no-input", "--deslicer-api-url", &api])
            .args(*argv)
            .output()
            .expect("live");
        let code = output.status.code();
        let ok = matches!(code, Some(0) | Some(4) | Some(15));
        record(results, &path, "live_read", ok, &format!("exit {code:?}"));
    }
}
