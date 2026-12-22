use chrono::Utc;
use di_cli::recovery::{create_backup, relocate_data_dir, restore_backup, upgrade, verify_backup};
use di_cli::{run, Cli, Command};
use di_design_ir::{DesignIrDocument, IrStore};
use di_handoff::{write_bundle, HandoffManifest, HandoffValidation, ValidationStatus};
use di_workbench::phase2::Workspace;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use serde_json::Value;
use tempfile::TempDir;

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

fn cli(command: Command) -> Cli {
    Cli { command, json: true }
}

fn seed_data_dir(dir: &Path) -> (String, String, String, String) {
    let ws = Workspace::open(&dir.join("diw.sqlite"), &migrations_dir()).unwrap();
    let project = ws.create_project("Recovery Project").unwrap();
    ws.save_brief(&project.id, "human", vec!["fact".into()], vec![], vec![], None)
        .unwrap();
    drop(ws);

    // IR document tied to the project.
    let raw = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/design-intelligence-workbench/examples/design-ir-minimal.example.json"),
    )
    .unwrap();
    let mut doc: DesignIrDocument = serde_json::from_str(&raw).unwrap();
    doc.project_id = project.id.as_str().to_string();
    doc.document_id = "doc-recovery-001".into();
    doc.version = 1;
    doc.created_at = Utc::now();
    doc.created_by = "human".into();
    let conn = Connection::open(dir.join("diw.sqlite")).unwrap();
    let record = IrStore::new(&conn).insert(&doc).unwrap();
    let ir_hash = record.content_hash;
    drop(conn);

    // Asset payload and handoff bundle stored in the data directory.
    fs::create_dir_all(dir.join("assets")).unwrap();
    let asset_bytes = b"authorized synthetic asset bytes";
    fs::write(dir.join("assets/sample.bin"), asset_bytes).unwrap();
    fs::create_dir_all(dir.join("handoffs")).unwrap();
    let manifest = HandoffManifest {
        manifest_version: "1.0.0".into(),
        project_id: project.id.as_str().to_string(),
        handoff_id: "hnd_rec".into(),
        version: 1,
        created_at: Utc::now(),
        design_baseline_id: "bas_rec".into(),
        design_ir_hash: ir_hash.clone(),
        penpot_refs: vec![],
        platforms: vec!["ios".into()],
        artifacts: vec![],
        contracts: vec![],
        validation: HandoffValidation {
            status: ValidationStatus::Passed,
            checks: vec![],
            limitations: vec![],
        },
    };
    let (bundle, _) = write_bundle(&serde_json::to_string(&manifest).unwrap(), &[]).unwrap();
    fs::write(dir.join("handoffs/h1.zip"), &bundle).unwrap();
    (
        project.id.as_str().to_string(),
        ir_hash,
        sha256(asset_bytes),
        sha256(&bundle),
    )
}

#[test]
fn backup_restore() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (project_id, ir_hash, asset_hash, handoff_hash) = seed_data_dir(root);

    let created = run(&cli(Command::BackupCreate { name: "nightly".into() }), root).unwrap();
    assert_eq!(created["command"], "backup.create");
    assert_eq!(created["files"], 2, "asset + handoff must be included");
    let verified = run(&cli(Command::BackupVerify { name: "nightly".into() }), root).unwrap();
    assert_eq!(verified["verified"], true);

    // Mutate database and payload files, then restore.
    {
        let conn = Connection::open(root.join("diw.sqlite")).unwrap();
        conn.execute("DELETE FROM projects WHERE id = ?1", [&project_id]).unwrap();
        conn.execute("DELETE FROM design_ir_documents WHERE project_id = ?1", [&project_id]).unwrap();
    }
    fs::write(root.join("assets/sample.bin"), b"corrupted").unwrap();
    fs::write(root.join("handoffs/h1.zip"), b"corrupted").unwrap();

    let restored = run(
        &cli(Command::BackupRestore { name: "nightly".into(), confirm: true }),
        root,
    )
    .unwrap();
    assert_eq!(restored["restored"], true);
    assert_eq!(restored["files"], 2);

    let conn = Connection::open(root.join("diw.sqlite")).unwrap();
    let name: String = conn
        .query_row("SELECT name FROM projects WHERE id = ?1", [&project_id], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Recovery Project");
    let restored_ir: String = conn
        .query_row(
            "SELECT content_hash FROM design_ir_documents WHERE project_id = ?1",
            [&project_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(restored_ir, ir_hash, "IR content hash must survive backup/restore");
    assert_eq!(sha256(&fs::read(root.join("assets/sample.bin")).unwrap()), asset_hash);
    assert_eq!(sha256(&fs::read(root.join("handoffs/h1.zip")).unwrap()), handoff_hash);

    // Data-directory move: validation, dry-run, apply with hash verification.
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("moved-data");
    let dry = relocate_data_dir(root, &target, false).unwrap();
    assert_eq!(dry["validated"], true);
    assert_eq!(dry["moved"], false);
    assert!(!target.exists(), "dry run must not move data");
    assert!(root.join("diw.sqlite").exists());

    assert!(relocate_data_dir(root, Path::new("../escape"), false).is_err());
    let nested = root.join("nested-target");
    assert!(relocate_data_dir(root, &nested, false).is_err(), "target inside source must be rejected");

    let moved = relocate_data_dir(root, &target, true).unwrap();
    assert_eq!(moved["moved"], true);
    assert!(!root.exists());
    assert!(target.join("diw.sqlite").exists());
    assert_eq!(sha256(&fs::read(target.join("assets/sample.bin")).unwrap()), asset_hash);
    assert_eq!(sha256(&fs::read(target.join("handoffs/h1.zip")).unwrap()), handoff_hash);
}

#[test]
fn corrupt_backup_rejection() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (project_id, _, _, _) = seed_data_dir(root);
    create_backup(root, "nightly").unwrap();

    // Tamper the backed-up database bytes while keeping the manifest.
    let db_backup = root.join("nightly.backup/diw.sqlite");
    let mut bytes = fs::read(&db_backup).unwrap();
    bytes.extend_from_slice(b"corrupted-tail");
    fs::write(&db_backup, &bytes).unwrap();

    // Keep a marker in the live database to prove rejection happens before any write.
    fs::write(root.join("assets/sample.bin"), b"live-data").unwrap();
    let error = restore_backup(root, "nightly").expect_err("corrupt backup must be rejected");
    assert!(
        error.0.contains("hash mismatch") || error.0.contains("corrupt"),
        "unexpected error: {}",
        error.0
    );
    let conn = Connection::open(root.join("diw.sqlite")).unwrap();
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM projects WHERE id = ?1", [&project_id], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1, "rejected restore must not modify live database");
    assert_eq!(fs::read(root.join("assets/sample.bin")).unwrap(), b"live-data");
    assert!(verify_backup(root, "nightly").is_err());

    // Tampering a payload file is also rejected.
    let dir2 = tempfile::tempdir().unwrap();
    let root2 = dir2.path();
    seed_data_dir(root2);
    create_backup(root2, "nightly").unwrap();
    fs::write(root2.join("nightly.backup/files/assets/sample.bin"), b"bad").unwrap();
    let error = verify_backup(root2, "nightly").expect_err("tampered payload must fail verification");
    assert!(error.0.contains("hash mismatch"), "unexpected error: {}", error.0);
}

#[test]
fn upgrade_integration() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let db = root.join("diw.sqlite");

    // Build a schema-v1 database using a copy of the real first migration.
    let temp_migrations = tempfile::tempdir().unwrap();
    let real_first = migrations_dir().join("001_initial.sql");
    fs::copy(&real_first, temp_migrations.path().join("001_initial.sql")).unwrap();
    fs::write(temp_migrations.path().join("002_broken.sql"), "CREATE TABLE broken (;").unwrap();
    {
        let mut conn = Connection::open(&db).unwrap();
        di_storage::apply_migrations_until(&mut conn, temp_migrations.path(), Some(1)).unwrap();
        conn.execute(
            "INSERT INTO projects(id, name, status, created_at, updated_at)
             VALUES ('prj-upgrade','Upgrade Project','active','2026-12-21T00:00:00Z','2026-12-21T00:00:00Z')",
            [],
        )
        .unwrap();
    }

    // Failed migration must roll back to the verified pre-upgrade backup.
    let error = upgrade(root, temp_migrations.path(), None).expect_err("broken migration must fail");
    assert!(error.0.contains("rolled back"), "unexpected error: {}", error.0);
    {
        let conn = Connection::open(&db).unwrap();
        let version: i64 = conn
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1);
        let name: String = conn
            .query_row("SELECT name FROM projects WHERE id = 'prj-upgrade'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "Upgrade Project");
    }
    let backups: Vec<_> = fs::read_dir(root)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.extension().and_then(|n| n.to_str()) == Some("backup")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("pre-upgrade-"))
                    .unwrap_or(false)
        })
        .collect();
    assert!(!backups.is_empty(), "pre-upgrade backup must exist");
    let backup_name = backups[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .trim_end_matches(".backup")
        .to_string();
    let verified = verify_backup(root, &backup_name).unwrap();
    assert_eq!(verified["verified"], true);

    // Successful upgrade applies all real migrations while preserving data.
    let name_before = backups.len();
    let result = upgrade(root, &migrations_dir(), None).unwrap();
    assert_eq!(result["upgraded"], true);
    assert_eq!(result["from_schema"], 1);
    assert!(result["to_schema"].as_u64().unwrap() > 1);
    assert!(name_before >= 1);
    let conn = Connection::open(&db).unwrap();
    let name: String = conn
        .query_row("SELECT name FROM projects WHERE id = 'prj-upgrade'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Upgrade Project");
    drop(conn);
    // The upgraded database opens through the CLI.
    let projects = run(&cli(Command::ProjectList), root).unwrap();
    assert_eq!(projects["projects"].as_array().unwrap().len(), 1);
}

#[test]
fn installer_smoke_test() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let binary = match std::env::var("DIW_CLI_BIN") {
        Ok(p) => PathBuf::from(p),
        Err(_) => repo.join("target/debug/di-cli"),
    };
    assert!(binary.is_file(), "build di-cli first: {}", binary.display());
    let root = TempDir::new().unwrap();
    let out = root.path().join("dist");
    let status = std::process::Command::new("sh")
        .arg(repo.join("packaging/build_release.sh"))
        .arg(&binary)
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success(), "release build failed");
    let archive = std::fs::read_dir(&out)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|e| e.to_str()) == Some("gz"))
        .expect("archive exists");
    let prefix = root.path().join("prefix");
    let status = std::process::Command::new("sh")
        .arg(repo.join("packaging/install.sh"))
        .arg(&archive)
        .arg(&prefix)
        .status()
        .unwrap();
    assert!(status.success(), "installer failed");
    let installed = prefix.join("bin/diw");
    assert!(installed.is_file());
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(prefix.join("share/doc/diw/release-manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["version"], "0.1.0");
    assert!(manifest["runtime"].as_str().unwrap().contains("no Docker"));

    let data = root.path().join("data");
    let run_installed = |args: &[&str]| {
        let output = std::process::Command::new(&installed)
            .args(args)
            .env_clear()
            .env("HOME", root.path())
            .env("DIW_DATA_DIR", &data)
            .env("PATH", "/nonexistent")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "standalone run failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    let version = run_installed(&["version"]);
    assert!(version.contains("0.1.0"), "{version}");
    assert!(version.contains("6.5"), "{version}");
    let _ = run_installed(&["project", "list"]);
    let backup = run_installed(&["backup", "create", "--name", "smoke"]);
    assert!(backup.contains("backup"), "{backup}");
    assert!(run_installed(&["backup", "verify", "--name", "smoke"]).contains("verified"));

    // Tampered archive must be rejected by the installer.
    let sum = archive.with_extension(format!(
        "{}.sha256",
        archive.extension().unwrap().to_string_lossy()
    ));
    std::fs::write(&sum, format!("{}  tampered\n", "0".repeat(64))).unwrap();
    let status = std::process::Command::new("sh")
        .arg(repo.join("packaging/install.sh"))
        .arg(&archive)
        .arg(root.path().join("bad-prefix"))
        .status()
        .unwrap();
    assert!(!status.success(), "checksum mismatch must fail");
}
