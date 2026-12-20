use clap::Parser;
use deslicer_cli::cli::{Cli, Command};
use deslicer_cli::schema::build_schema;

#[test]
fn fleet_advisory_certificate_parse_and_schema() {
    let cli = Cli::try_parse_from(["deslicer", "fleet", "apps", "list", "--limit", "10"]).unwrap();
    assert!(matches!(cli.command, Command::Fleet(_)));

    let cli = Cli::try_parse_from(["deslicer", "fleet", "hosts", "list", "--limit", "10"]).unwrap();
    assert!(matches!(cli.command, Command::Fleet(_)));

    let cli = Cli::try_parse_from([
        "deslicer",
        "fleet",
        "hosts",
        "show",
        "--host-id",
        "11111111-1111-4111-8111-111111111111",
    ])
    .unwrap();
    assert!(matches!(cli.command, Command::Fleet(_)));

    let cli = Cli::try_parse_from(["deslicer", "advisory", "summary"]).unwrap();
    assert!(matches!(cli.command, Command::Advisory(_)));

    let cli = Cli::try_parse_from(["deslicer", "certificate", "list"]).unwrap();
    assert!(matches!(cli.command, Command::Certificate(_)));

    let schema = build_schema(None).expect("schema");
    let commands = schema["commands"].as_array().unwrap();
    let install = commands
        .iter()
        .find(|c| c["path"] == "fleet apps install")
        .expect("install");
    assert_eq!(install["mutating"], true);
    assert_eq!(install["requires_yes"], true);

    let hosts_list = commands
        .iter()
        .find(|c| c["path"] == "fleet hosts list")
        .expect("fleet hosts list");
    assert_eq!(hosts_list["mutating"], false);
    assert_eq!(hosts_list["paginated"], true);
    let examples = hosts_list["examples"].as_array().expect("examples");
    assert!(examples
        .iter()
        .any(|e| e.as_str() == Some("deslicer fleet hosts list --limit 50")));

    let preview = commands
        .iter()
        .find(|c| c["path"] == "certificate deploy-preview")
        .expect("preview");
    assert_eq!(preview["mutating"], false);
}
