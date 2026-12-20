use clap::Parser;
use deslicer_cli::cli::{Cli, Command};
use deslicer_cli::schema::build_schema;

#[test]
fn integration_parse_and_schema() {
    let cli = Cli::try_parse_from(["deslicer", "integration", "list", "--limit", "10"]).unwrap();
    assert!(matches!(cli.command, Command::Integration(_)));

    let cli = Cli::try_parse_from([
        "deslicer",
        "integration",
        "enable",
        "--id",
        "11111111-1111-4111-8111-111111111111",
    ])
    .unwrap();
    assert!(matches!(cli.command, Command::Integration(_)));

    let schema = build_schema(None).expect("schema");
    let commands = schema["commands"].as_array().unwrap();
    let enable = commands
        .iter()
        .find(|c| c["path"] == "integration enable")
        .expect("enable");
    assert_eq!(enable["mutating"], true);
    assert_eq!(enable["requires_yes"], true);

    let list = commands
        .iter()
        .find(|c| c["path"] == "integration list")
        .expect("list");
    assert_eq!(list["mutating"], false);
    assert_eq!(list["paginated"], true);
}
