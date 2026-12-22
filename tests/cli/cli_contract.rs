use chrono::Utc;
use di_cli::{format_output, parse, run, safe_name, Cli, Command, HELP};
use di_handoff::{write_bundle, HandoffManifest, HandoffValidation, ValidationStatus};
use serde_json::json;
use std::fs;

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}

fn data_dir() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}

fn cli(command: Command) -> Cli {
    Cli {
        command,
        json: true,
    }
}

#[test]
fn cli_integration_tests() {
    let dir = data_dir();
    let root = dir.path();

    let value = run(&cli(Command::ProjectList), root).expect("project list");
    assert_eq!(value["command"], "project.list");
    assert_eq!(value["projects"].as_array().unwrap().len(), 0);
    assert!(format_output(&value, true).starts_with('{'));

    let value =
        run(&cli(Command::ImportValidate { import_id: None }), root).expect("import validate");
    assert_eq!(value["command"], "import.validate");
    assert_eq!(value["batches"].as_array().unwrap().len(), 0);

    // A handoff bundle is created with the handoff crate and verified through the CLI.
    let manifest = HandoffManifest {
        manifest_version: "1.0.0".into(),
        project_id: "prj_demo".into(),
        handoff_id: "hnd_demo".into(),
        version: 1,
        created_at: Utc::now(),
        design_baseline_id: "bas_demo".into(),
        design_ir_hash: "abc".into(),
        penpot_refs: vec![],
        platforms: vec!["web".into()],
        artifacts: vec![],
        contracts: vec![],
        validation: HandoffValidation {
            status: ValidationStatus::Passed,
            checks: vec![],
            limitations: vec![],
        },
    };
    let manifest_json = serde_json::to_string(&manifest).expect("manifest json");
    let (bytes, _) = write_bundle(&manifest_json, &[]).expect("bundle written");
    fs::write(root.join("h1.zip"), bytes).expect("bundle saved");
    let value = run(&cli(Command::HandoffVerify { name: "h1".into() }), root).expect("verify");
    assert_eq!(value["verified"], true);
    assert_eq!(value["artifacts"], 0);
}

#[test]
fn help_parse_snapshot() {
    assert_eq!(
        parse(&args(&["--help"])).expect("help parses").map(|_| ()),
        None
    );
    assert!(HELP.contains("backup restore --name NAME --confirm"));
    assert!(HELP.contains("--json     machine-readable output"));

    let parsed = parse(&args(&["--json", "project", "list"]))
        .expect("parse")
        .expect("cli");
    assert!(parsed.json);
    assert_eq!(parsed.command, Command::ProjectList);

    let parsed = parse(&args(&[
        "backup",
        "restore",
        "--name",
        "nightly",
        "--confirm",
    ]))
    .expect("parse")
    .expect("cli");
    assert_eq!(
        parsed.command,
        Command::BackupRestore {
            name: "nightly".into(),
            confirm: true
        }
    );

    assert!(parse(&args(&[])).is_err());
    assert!(parse(&args(&["unknown"])).is_err());
    assert!(parse(&args(&["--secret", "token", "project", "list"])).is_err());
    assert!(parse(&args(&["task", "list"])).is_err());
    assert_eq!(format_output(&json!({"command":"x"}), false), "x:");
}

#[test]
fn path_safety() {
    for bad in [
        "../secrets",
        "/etc/passwd",
        "a/b",
        "a\\b",
        "",
        "--token",
        "a b",
    ] {
        assert!(safe_name(bad).is_err(), "accepted {bad}");
    }
    assert!(safe_name("nightly-2026.12").is_ok());

    // No arbitrary path or secret can be passed as a value: parse rejects flags
    // and run rejects path separators before touching the filesystem.
    let dir = data_dir();
    let bad = Cli {
        command: Command::BackupCreate {
            name: "../escape".into(),
        },
        json: true,
    };
    assert!(run(&bad, dir.path()).is_err());

    let parsed = parse(&args(&["handoff", "verify", "--name", "/tmp/evil.zip"])).expect("parse");
    assert!(parsed.is_some());
    let bad = parsed.unwrap();
    assert!(run(&bad, dir.path()).is_err());
}

#[test]
fn backup_restore_command_tests() {
    let dir = data_dir();
    let root = dir.path();

    // Restore without explicit confirmation is refused, with no file changes.
    let no_confirm = Cli {
        command: Command::BackupRestore {
            name: "nightly".into(),
            confirm: false,
        },
        json: true,
    };
    let error = run(&no_confirm, root).expect_err("confirmation required");
    assert!(error.0.contains("--confirm"));

    let value = run(
        &cli(Command::BackupCreate {
            name: "nightly".into(),
        }),
        root,
    )
    .expect("backup");
    assert_eq!(value["command"], "backup.create");
    assert!(root.join("nightly.sqlite").exists());

    let value = run(
        &cli(Command::BackupRestore {
            name: "nightly".into(),
            confirm: true,
        }),
        root,
    )
    .expect("restore");
    assert_eq!(value["restored"], true);
    assert!(root.join("diw.sqlite").exists());

    let audit = fs::read_to_string(root.join("audit.jsonl")).expect("audit log");
    assert!(audit.contains("backup.create"));
    assert!(audit.contains("backup.restore"));

    let value = run(&cli(Command::ProjectList), root).expect("project list after restore");
    assert_eq!(value["projects"].as_array().unwrap().len(), 0);
}
