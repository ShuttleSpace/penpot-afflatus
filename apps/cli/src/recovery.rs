//! P7-03 recovery commands: verified backups, upgrade with rollback and validated data-dir moves.
use crate::{audit, fail, file_in, open_store, CliError};
use chrono::Utc;
use di_handoff::sha256_hex;
use di_storage::{apply_migrations_until, backup_database};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DATA_FORMAT_VERSION: &str = "6.5";
pub const MIN_SCHEMA_VERSION: u32 = 1;

fn integrity_ok(path: &Path) -> Result<(), CliError> {
    let conn = Connection::open(path).map_err(|e| fail(format!("backup unreadable: {e}")))?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| fail(format!("backup integrity_check failed: {e}")))?;
    if check != "ok" {
        return Err(fail(format!("backup corrupt: integrity_check={check}")));
    }
    Ok(())
}

fn collect_relative_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), CliError> {
    let base = root.join(dir);
    if !base.exists() {
        return Ok(());
    }
    let mut stack = vec![base];
    while let Some(current) = stack.pop() {
        for entry in fs::read_dir(&current).map_err(|e| fail(format!("backup walk: {e}")))? {
            let entry = entry.map_err(|e| fail(format!("backup walk: {e}")))?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .map_err(|e| fail(format!("backup path: {e}")))?;
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    Ok(())
}

fn payload_files(dir: &Path) -> Result<Vec<String>, CliError> {
    let mut files = Vec::new();
    collect_relative_files(dir, Path::new("handoffs"), &mut files)?;
    collect_relative_files(dir, Path::new("assets"), &mut files)?;
    for entry in fs::read_dir(dir).map_err(|e| fail(format!("backup list: {e}")))? {
        let entry = entry.map_err(|e| fail(format!("backup list: {e}")))?;
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("zip") {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                files.push(name.to_string());
            }
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn backup_dir_for(dir: &Path, name: &str) -> Result<PathBuf, CliError> {
    Ok(file_in(dir, &format!("{name}.backup"))?)
}

/// Creates `<name>.sqlite` (legacy database copy) and `<name>.backup/` with a
/// manifest of SHA-256 hashes covering the database, assets and handoff bundles.
pub fn create_backup(dir: &Path, name: &str) -> Result<Value, CliError> {
    let safe = crate::safe_name(name)?;
    let sqlite = file_in(dir, &format!("{safe}.sqlite"))?;
    if sqlite.exists() {
        return Err(fail("backup destination already exists"));
    }
    let backup_root = backup_dir_for(dir, safe)?;
    if backup_root.exists() {
        return Err(fail("backup directory already exists"));
    }
    let db_path = dir.join("diw.sqlite");
    if db_path.exists() {
        // Back up the on-disk schema as-is so upgrade can roll back before any migration runs.
        let conn =
            rusqlite::Connection::open(&db_path).map_err(|e| fail(format!("backup: {e}")))?;
        backup_database(&conn, &sqlite).map_err(|e| fail(format!("backup: {e}")))?;
    } else {
        let store = open_store(dir)?;
        backup_database(&store.conn(), &sqlite).map_err(|e| fail(format!("backup: {e}")))?;
    }
    integrity_ok(&sqlite)?;

    fs::create_dir_all(backup_root.join("files")).map_err(|e| fail(format!("backup dir: {e}")))?;
    let db_target = backup_root.join("diw.sqlite");
    fs::copy(&sqlite, &db_target).map_err(|e| fail(format!("backup copy: {e}")))?;
    let db_bytes = fs::read(&db_target).map_err(|e| fail(format!("backup read: {e}")))?;
    let mut files = Vec::new();
    for rel in payload_files(dir)? {
        let source = dir.join(&rel);
        let bytes = fs::read(&source).map_err(|e| fail(format!("backup read {rel}: {e}")))?;
        let target = backup_root.join("files").join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| fail(format!("backup copy: {e}")))?;
        }
        fs::write(&target, &bytes).map_err(|e| fail(format!("backup copy: {e}")))?;
        files.push(json!({
            "path": rel,
            "bytes": bytes.len(),
            "sha256": sha256_hex(&bytes),
        }));
    }
    let manifest = json!({
        "format_version": "1.0",
        "name": safe,
        "created_at": Utc::now().to_rfc3339(),
        "cli_version": CLI_VERSION,
        "data_format_version": DATA_FORMAT_VERSION,
        "database": {
            "file": "diw.sqlite",
            "bytes": db_bytes.len(),
            "sha256": sha256_hex(&db_bytes),
        },
        "files": files,
    });
    fs::write(
        backup_root.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest).map_err(|e| fail(e.to_string()))?,
    )
    .map_err(|e| fail(format!("backup manifest: {e}")))?;
    audit(dir, "backup.create", safe, "ok")?;
    Ok(json!({
        "command": "backup.create",
        "name": safe,
        "path": sqlite.file_name().unwrap().to_string_lossy(),
        "backup_dir": backup_root.file_name().unwrap().to_string_lossy(),
        "database_sha256": manifest["database"]["sha256"],
        "files": manifest["files"].as_array().map(|a| a.len()).unwrap_or(0),
    }))
}

/// Verifies a backup's manifest, hashes and SQLite integrity without restoring it.
pub fn verify_backup(dir: &Path, name: &str) -> Result<Value, CliError> {
    let safe = crate::safe_name(name)?;
    let backup_root = backup_dir_for(dir, safe)?;
    if !backup_root.is_dir() {
        let legacy = file_in(dir, &format!("{safe}.sqlite"))?;
        if !legacy.is_file() {
            return Err(fail("backup not found"));
        }
        integrity_ok(&legacy)?;
        let bytes = fs::read(&legacy).map_err(|e| fail(format!("backup read: {e}")))?;
        return Ok(json!({
            "command": "backup.verify",
            "name": safe,
            "verified": true,
            "legacy": true,
            "database_sha256": sha256_hex(&bytes),
            "files": 0,
        }));
    }
    let manifest_bytes =
        fs::read(backup_root.join("manifest.json")).map_err(|e| fail(format!("manifest: {e}")))?;
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|e| fail(format!("manifest: {e}")))?;
    if manifest["name"].as_str() != Some(safe) {
        return Err(fail("backup manifest name mismatch"));
    }
    let db_path = backup_root.join("diw.sqlite");
    let db_bytes = fs::read(&db_path).map_err(|e| fail(format!("backup read: {e}")))?;
    let expected = manifest["database"]["sha256"].as_str().unwrap_or("");
    let actual = sha256_hex(&db_bytes);
    if expected != actual {
        return Err(fail(format!(
            "backup database hash mismatch: expected {expected}, found {actual}"
        )));
    }
    integrity_ok(&db_path)?;
    let files = manifest["files"].as_array().cloned().unwrap_or_default();
    for file in &files {
        let rel = file["path"]
            .as_str()
            .ok_or_else(|| fail("manifest file path"))?;
        validate_relative(rel)?;
        let bytes = fs::read(backup_root.join("files").join(rel))
            .map_err(|e| fail(format!("backup file {rel}: {e}")))?;
        let expected = file["sha256"].as_str().unwrap_or("");
        let actual = sha256_hex(&bytes);
        if expected != actual {
            return Err(fail(format!(
                "backup file {rel} hash mismatch: expected {expected}, found {actual}"
            )));
        }
    }
    Ok(json!({
        "command": "backup.verify",
        "name": safe,
        "verified": true,
        "database_sha256": actual,
        "files": files.len(),
    }))
}

/// Restores a verified backup atomically; corrupt backups are rejected before any write.
pub fn restore_backup(dir: &Path, name: &str) -> Result<Value, CliError> {
    let safe = crate::safe_name(name)?;
    let verified = verify_backup(dir, safe)?;
    let backup_root = backup_dir_for(dir, safe)?;
    let target_db = dir.join("diw.sqlite");
    let staging_db = dir.join("diw.sqlite.restore.tmp");
    if verified["legacy"].as_bool() == Some(true) {
        let source = file_in(dir, &format!("{safe}.sqlite"))?;
        fs::copy(&source, &staging_db).map_err(|e| fail(format!("restore: {e}")))?;
    } else {
        let source = backup_root.join("diw.sqlite");
        fs::copy(&source, &staging_db).map_err(|e| fail(format!("restore: {e}")))?;
        let manifest: Value = serde_json::from_slice(
            &fs::read(backup_root.join("manifest.json")).map_err(|e| fail(e.to_string()))?,
        )
        .map_err(|e| fail(format!("manifest: {e}")))?;
        // Copy payload files through a staging tree first; only commit after every file verified.
        for file in manifest["files"].as_array().cloned().unwrap_or_default() {
            let rel = file["path"]
                .as_str()
                .ok_or_else(|| fail("manifest file path"))?;
            validate_relative(rel)?;
            let source = backup_root.join("files").join(rel);
            let staged = dir.join(format!("{rel}.restore.tmp"));
            if let Some(parent) = staged.parent() {
                fs::create_dir_all(parent).map_err(|e| fail(format!("restore: {e}")))?;
            }
            fs::copy(&source, &staged).map_err(|e| fail(format!("restore: {e}")))?;
        }
        for file in manifest["files"].as_array().cloned().unwrap_or_default() {
            let rel = file["path"]
                .as_str()
                .ok_or_else(|| fail("manifest file path"))?;
            let destination = dir.join(rel);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|e| fail(format!("restore: {e}")))?;
            }
            fs::rename(dir.join(format!("{rel}.restore.tmp")), &destination)
                .map_err(|e| fail(format!("restore: {e}")))?;
        }
    }
    integrity_ok(&staging_db)?;
    // Drop stale WAL/SHM from the previous database before swapping the main file.
    for suffix in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{suffix}", target_db.display()));
        if side.exists() {
            fs::remove_file(&side).map_err(|e| fail(format!("restore sidecar: {e}")))?;
        }
    }
    fs::rename(&staging_db, &target_db).map_err(|e| fail(format!("restore swap: {e}")))?;
    audit(dir, "backup.restore", safe, "ok")?;
    Ok(json!({
        "command": "backup.restore",
        "name": safe,
        "restored": true,
        "database_sha256": verified["database_sha256"],
        "files": verified["files"],
    }))
}

fn schema_version(conn: &Connection) -> u32 {
    conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |r| r.get::<_, i64>(0),
    )
    .map(|v| v as u32)
    .unwrap_or(0)
}

/// Runs pending migrations after creating a verified backup; any failure restores the backup.
pub fn upgrade(
    dir: &Path,
    migrations: &Path,
    target_version: Option<u32>,
) -> Result<Value, CliError> {
    let db = dir.join("diw.sqlite");
    let fresh = !db.exists();
    let from = if fresh {
        0
    } else {
        let conn = Connection::open(&db).map_err(|e| fail(format!("upgrade open: {e}")))?;
        schema_version(&conn)
    };
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let mut backup_name = format!("pre-upgrade-{stamp}");
    let mut suffix = 1;
    while dir.join(format!("{backup_name}.sqlite")).exists()
        || dir.join(format!("{backup_name}.backup")).exists()
    {
        backup_name = format!("pre-upgrade-{stamp}-{suffix}");
        suffix += 1;
    }
    let backup = create_backup(dir, &backup_name)?;
    let backup_sha = backup["database_sha256"].clone();

    let attempt = (|| -> Result<u32, CliError> {
        let mut conn = Connection::open(&db).map_err(|e| fail(format!("upgrade open: {e}")))?;
        apply_migrations_until(&mut conn, migrations, target_version)
            .map_err(|e| fail(format!("upgrade migration: {e}")))?;
        Ok(schema_version(&conn))
    })();
    match attempt {
        Ok(to) => {
            audit(dir, "upgrade.applied", &format!("{from}->{to}"), "ok")?;
            Ok(json!({
                "command": "upgrade",
                "from_schema": from,
                "to_schema": to,
                "backup": backup_name,
                "backup_sha256": backup_sha,
                "upgraded": true,
            }))
        }
        Err(error) => {
            let restored = restore_backup(dir, &backup_name);
            let _ = audit(dir, "upgrade.rollback", &backup_name, "ok");
            match restored {
                Ok(_) => Err(fail(format!("{error}; rolled back to verified backup {backup_name}"))),
                Err(restore_error) => Err(fail(format!(
                    "{error}; ROLLBACK FAILED ({restore_error}); manual restore backup {backup_name}"
                ))),
            }
        }
    }
}

fn validate_relative(rel: &str) -> Result<(), CliError> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') {
        return Err(fail(format!("unsafe relative path: {rel}")));
    }
    let path = Path::new(rel);
    if path
        .components()
        .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return Err(fail(format!("unsafe relative path: {rel}")));
    }
    Ok(())
}

fn validate_destination(from: &Path, to: &Path) -> Result<(), CliError> {
    if to.as_os_str().is_empty() {
        return Err(fail("destination path is required"));
    }
    if to.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(fail("destination must not contain '..'"));
    }
    let to_abs = if to.is_absolute() {
        to.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| fail(format!("cwd: {e}")))?
            .join(to)
    };
    let from_abs = fs::canonicalize(from).map_err(|e| fail(format!("source data dir: {e}")))?;
    let parent = to_abs
        .parent()
        .ok_or_else(|| fail("destination needs a parent directory"))?;
    let parent_canon =
        fs::canonicalize(parent).map_err(|e| fail(format!("destination parent invalid: {e}")))?;
    let destination_canon = parent_canon.join(
        to_abs
            .file_name()
            .ok_or_else(|| fail("destination needs a file name"))?,
    );
    if destination_canon.starts_with(&from_abs) || from_abs.starts_with(&destination_canon) {
        return Err(fail("source and destination cannot contain each other"));
    }
    if destination_canon.exists() {
        if !destination_canon.is_dir() {
            return Err(fail("destination exists and is not a directory"));
        }
        let non_empty = fs::read_dir(&destination_canon)
            .map_err(|e| fail(format!("destination unreadable: {e}")))?
            .next()
            .is_some();
        if non_empty {
            return Err(fail("destination directory is not empty"));
        }
    }
    if !from.is_dir() {
        return Err(fail("source data dir does not exist"));
    }
    Ok(())
}

fn tree_entries(root: &Path) -> Result<Vec<(String, u64, String)>, CliError> {
    fn walk(
        root: &Path,
        current: &Path,
        out: &mut Vec<(String, u64, String)>,
    ) -> Result<(), CliError> {
        for entry in fs::read_dir(current).map_err(|e| fail(format!("walk: {e}")))? {
            let entry = entry.map_err(|e| fail(format!("walk: {e}")))?;
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out)?;
            } else if path.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .map_err(|e| fail(format!("walk: {e}")))?
                    .to_string_lossy()
                    .to_string();
                let bytes = fs::read(&path).map_err(|e| fail(format!("walk read: {e}")))?;
                out.push((rel, bytes.len() as u64, sha256_hex(&bytes)));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Validates a data-directory move; dry-run only reports the plan, apply copies,
/// verifies every file hash and only then removes the source directory.
pub fn relocate_data_dir(from: &Path, to: &Path, apply: bool) -> Result<Value, CliError> {
    validate_destination(from, to)?;
    let entries = tree_entries(from)?;
    let bytes: u64 = entries.iter().map(|e| e.1).sum();
    if !apply {
        return Ok(json!({
            "command": "data.move",
            "dry_run": true,
            "validated": true,
            "from": from.to_string_lossy(),
            "to": to.to_string_lossy(),
            "files": entries.len(),
            "bytes": bytes,
            "moved": false,
        }));
    }
    let to_abs = if to.is_absolute() {
        to.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| fail(format!("cwd: {e}")))?
            .join(to)
    };
    fs::create_dir_all(&to_abs).map_err(|e| fail(format!("destination create: {e}")))?;
    for (rel, _, _) in &entries {
        let source = from.join(rel);
        let target = to_abs.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| fail(format!("copy: {e}")))?;
        }
        fs::copy(&source, &target).map_err(|e| fail(format!("copy {rel}: {e}")))?;
    }
    let copied = tree_entries(&to_abs)?;
    if copied != entries {
        let _ = fs::remove_dir_all(&to_abs);
        return Err(fail("data move verification failed; source kept intact"));
    }
    fs::remove_dir_all(from).map_err(|e| fail(format!("source cleanup: {e}")))?;
    audit(&to_abs, "data.move", &to_abs.to_string_lossy(), "ok").ok();
    Ok(json!({
        "command": "data.move",
        "dry_run": false,
        "validated": true,
        "from": from.to_string_lossy(),
        "to": to_abs.to_string_lossy(),
        "files": entries.len(),
        "bytes": bytes,
        "moved": true,
    }))
}
