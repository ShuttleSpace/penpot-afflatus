//! SQLite persistence: atomic migrations, single-writer lock, rights/lineage queries,
//! transactional revocation, durable workflow tasks and outbox.
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use di_application::{
    AppError, AssetRightsRecord, AuditEvent, IdempotencyRecord, JobPort, OutboxDraft, OutboxRecord,
    RevocationOutcome, RevocationRequest, RightsPort, TaskRecord, TaskUpdate, WorkflowDraft,
    WorkflowRecord,
};
use di_domain::{
    backoff_seconds, validate_acyclic, AssetId, Grant, GrantId, IdempotencyKey, OperationFlags,
    OriginKind, OutboxEventId, PolicySnapshotId, PolicyStatus, Sha256Digest, SourceId,
    SourcePolicy, SubjectType, TaskId, WorkflowRunId, WorkflowTaskState,
};
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

pub mod phase2;
pub mod phase3;
pub mod phase4;

const SCHEMA_MIGRATIONS: &str = "schema_migrations";

#[derive(Debug)]
pub enum StorageError {
    Sqlite(rusqlite::Error),
    Io(io::Error),
    InvalidMigration(String),
    ChecksumMismatch {
        version: u32,
        expected: String,
        actual: String,
    },
    ForeignKeyViolation(String),
    Locked,
    Corrupt(String),
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "sqlite error: {e}"),
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::InvalidMigration(e) => write!(f, "invalid migration: {e}"),
            Self::ChecksumMismatch {
                version,
                expected,
                actual,
            } => write!(
                f,
                "migration {version} checksum mismatch: expected {expected}, found {actual}"
            ),
            Self::ForeignKeyViolation(e) => write!(f, "foreign key violation: {e}"),
            Self::Locked => write!(f, "database is locked by another writer"),
            Self::Corrupt(e) => write!(f, "corrupt persisted value: {e}"),
        }
    }
}
impl std::error::Error for StorageError {}
impl From<rusqlite::Error> for StorageError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value)
    }
}
impl From<io::Error> for StorageError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}
impl From<StorageError> for AppError {
    fn from(value: StorageError) -> Self {
        AppError::Storage(value.to_string())
    }
}

fn app_storage<E: std::fmt::Display>(e: E) -> AppError {
    AppError::Storage(e.to_string())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn ts(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse_ts(value: &str) -> Result<DateTime<Utc>, StorageError> {
    DateTime::parse_from_rfc3339(value)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| StorageError::Corrupt(format!("timestamp {value:?}: {e}")))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    pub version: u32,
    pub name: String,
    pub path: PathBuf,
    pub checksum: String,
    pub sql: String,
}

pub fn load_migrations(dir: &Path) -> Result<Vec<Migration>, StorageError> {
    let mut migrations = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| {
        StorageError::Io(io::Error::new(e.kind(), format!("{}: {e}", dir.display())))
    })?;
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("sql") {
            continue;
        }
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| StorageError::InvalidMigration("non-utf8 migration name".into()))?
            .to_string();
        let digits: String = file_name
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let version: u32 = digits.parse().map_err(|_| {
            StorageError::InvalidMigration(format!("{file_name}: missing numeric version prefix"))
        })?;
        let bytes = fs::read(&path)?;
        let sql = String::from_utf8(bytes.clone())
            .map_err(|_| StorageError::InvalidMigration(format!("{file_name}: not UTF-8")))?;
        migrations.push(Migration {
            version,
            name: file_name,
            path,
            checksum: sha256_hex(&bytes),
            sql,
        });
    }
    migrations.sort_by_key(|m| m.version);
    for pair in migrations.windows(2) {
        if pair[0].version == pair[1].version {
            return Err(StorageError::InvalidMigration(format!(
                "duplicate migration version {}",
                pair[0].version
            )));
        }
    }
    Ok(migrations)
}

pub fn configure_connection(conn: &Connection, path_is_file: bool) -> Result<(), StorageError> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
    if path_is_file {
        let _: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        conn.execute_batch("PRAGMA synchronous = NORMAL;")?;
    }
    Ok(())
}

fn ensure_migration_table(conn: &Connection) -> Result<(), StorageError> {
    conn.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS {SCHEMA_MIGRATIONS} (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            checksum TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );"
    ))?;
    Ok(())
}

/// Apply all migrations in ascending order. Existing migrations are verified by checksum; a
/// mismatch rolls back without any schema change.
pub fn apply_migrations(conn: &mut Connection, dir: &Path) -> Result<Vec<Migration>, StorageError> {
    apply_migrations_until(conn, dir, None)
}

pub fn apply_migrations_until(
    conn: &mut Connection,
    dir: &Path,
    through_version: Option<u32>,
) -> Result<Vec<Migration>, StorageError> {
    let migrations = load_migrations(dir)?;
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let result = (|| -> Result<Vec<Migration>, StorageError> {
        ensure_migration_table(conn)?;
        let mut applied: HashMap<u32, String> = HashMap::new();
        {
            let mut stmt = conn.prepare(&format!(
                "SELECT version, checksum FROM {SCHEMA_MIGRATIONS} ORDER BY version"
            ))?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (version, checksum) = row?;
                applied.insert(version, checksum);
            }
        }
        for (version, expected) in &applied {
            let found = migrations
                .iter()
                .find(|m| m.version == *version)
                .ok_or_else(|| {
                    StorageError::InvalidMigration(format!(
                        "database records migration {version} which is not present on disk"
                    ))
                })?;
            // stored checksum is "<sha256>:<name>" to detect renames too
            let stored_summary = format!("{}:{}", found.checksum, found.name);
            let stored_checksum = expected.split(':').next().unwrap_or("");
            if stored_checksum != found.checksum {
                return Err(StorageError::ChecksumMismatch {
                    version: *version,
                    expected: stored_summary,
                    actual: found.checksum.clone(),
                });
            }
        }
        let mut freshly_applied = Vec::new();
        for migration in migrations {
            if applied.contains_key(&migration.version) {
                continue;
            }
            if through_version
                .map(|max| migration.version > max)
                .unwrap_or(false)
            {
                continue;
            }
            conn.execute_batch(&migration.sql).map_err(|e| {
                StorageError::InvalidMigration(format!("migration {} failed: {e}", migration.name))
            })?;
            conn.execute(
                &format!(
                    "INSERT INTO {SCHEMA_MIGRATIONS}(version, name, checksum, applied_at) VALUES (?1, ?2, ?3, ?4)"
                ),
                params![
                    migration.version,
                    migration.name,
                    format!("{}:{}", migration.checksum, migration.name),
                    ts(Utc::now())
                ],
            )?;
            freshly_applied.push(migration);
        }
        Ok(freshly_applied)
    })();
    match &result {
        Ok(_) => conn.execute_batch("COMMIT")?,
        Err(_) => {
            let _ = conn.execute_batch("ROLLBACK");
        }
    }
    let applied_now = result?;
    // Foreign-key audit after commit; any violation is reported, never ignored.
    {
        let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            let table: String = row.get(0)?;
            let rowid: Option<i64> = row.get(1)?;
            return Err(StorageError::ForeignKeyViolation(format!(
                "table {table} row {rowid:?}"
            )));
        }
    }
    Ok(applied_now)
}

/// Online-safe backup via VACUUM INTO; destination must not exist.
pub fn backup_database(conn: &Connection, destination: &Path) -> Result<(), StorageError> {
    if destination.exists() {
        return Err(StorageError::Io(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "backup destination already exists",
        )));
    }
    let escaped = destination.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{escaped}'"))?;
    let backup = Connection::open(destination)?;
    let check: String = backup.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if check != "ok" {
        return Err(StorageError::Corrupt(format!(
            "backup integrity_check: {check}"
        )));
    }
    Ok(())
}

#[cfg(unix)]
fn try_lock_file(file: &File) -> io::Result<bool> {
    use std::os::unix::io::AsRawFd;
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc == 0 {
        return Ok(true);
    }
    let err = io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::EWOULDBLOCK) || err.raw_os_error() == Some(libc::EAGAIN) {
        return Ok(false);
    }
    Err(err)
}

#[cfg(unix)]
fn unlock_file(file: &File) {
    use std::os::unix::io::AsRawFd;
    unsafe {
        libc::flock(file.as_raw_fd(), libc::LOCK_UN);
    }
}

#[cfg(windows)]
mod windows_lock {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::io::AsRawHandle;

    #[repr(C)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        h_event: *mut c_void,
    }

    impl Overlapped {
        fn zeroed() -> Self {
            Self {
                internal: 0,
                internal_high: 0,
                offset: 0,
                offset_high: 0,
                h_event: std::ptr::null_mut(),
            }
        }
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LockFileEx(
            file: *mut c_void,
            flags: u32,
            reserved: u32,
            low: u32,
            high: u32,
            overlapped: *mut Overlapped,
        ) -> i32;
        fn UnlockFileEx(
            file: *mut c_void,
            reserved: u32,
            low: u32,
            high: u32,
            overlapped: *mut Overlapped,
        ) -> i32;
    }

    pub fn try_lock(file: &File) -> io::Result<bool> {
        let mut overlapped = Overlapped::zeroed();
        let acquired = unsafe {
            LockFileEx(
                file.as_raw_handle() as *mut c_void,
                0x3, // LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY
                0,
                u32::MAX,
                u32::MAX,
                &mut overlapped,
            )
        };
        if acquired != 0 {
            return Ok(true);
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(33) {
            return Ok(false);
        }
        Err(err)
    }

    pub fn unlock(file: &File) {
        let mut overlapped = Overlapped::zeroed();
        unsafe {
            UnlockFileEx(
                file.as_raw_handle() as *mut c_void,
                0,
                u32::MAX,
                u32::MAX,
                &mut overlapped,
            );
        }
    }
}

#[cfg(windows)]
fn try_lock_file(file: &File) -> io::Result<bool> {
    windows_lock::try_lock(file)
}

#[cfg(windows)]
fn unlock_file(file: &File) {
    windows_lock::unlock(file);
}

#[cfg(not(any(unix, windows)))]
fn try_lock_file(_file: &File) -> io::Result<bool> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "single-writer lock is unsupported on this platform",
    ))
}

#[cfg(not(any(unix, windows)))]
fn unlock_file(_file: &File) {}

/// Advisory single-writer lock using the platform's process-released lock. The kernel releases
/// the lock if the process dies, so stale owner metadata never blocks recovery.
pub struct SingleWriterLock {
    file: File,
    path: PathBuf,
}

impl SingleWriterLock {
    pub fn acquire(data_dir: &Path) -> Result<Self, StorageError> {
        fs::create_dir_all(data_dir)?;
        let path = data_dir.join("writer.lock");
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        if !try_lock_file(&file)? {
            return Err(StorageError::Locked);
        }
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let metadata = serde_json::json!({
            "pid": std::process::id(),
            "nonce": nonce.to_string(),
        });
        file.set_len(0)?;
        use std::io::Seek;
        file.seek(io::SeekFrom::Start(0))?;
        file.write_all(format!("{metadata}\n").as_bytes())?;
        file.sync_data()?;
        Ok(Self { file, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SingleWriterLock {
    fn drop(&mut self) {
        unlock_file(&self.file);
    }
}

#[derive(Debug, Clone)]
pub struct AssetRow {
    pub id: AssetId,
    pub sha256: Sha256Digest,
    pub relative_path: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub origin_kind: OriginKind,
    pub policy_snapshot_id: Option<PolicySnapshotId>,
    pub retention_until: Option<DateTime<Utc>>,
    pub policy_invalidated_at: Option<DateTime<Utc>>,
    pub rights_state: String,
    pub source_id: Option<SourceId>,
    pub created_at: DateTime<Utc>,
}

pub struct SqliteStore {
    conn: Mutex<Connection>,
}

impl SqliteStore {
    pub fn open(path: &Path, migrations_dir: &Path) -> Result<Self, StorageError> {
        let mut conn = Connection::open(path)?;
        configure_connection(&conn, true)?;
        apply_migrations(&mut conn, migrations_dir)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn open_in_memory(migrations_dir: &Path) -> Result<Self, StorageError> {
        let mut conn = Connection::open_in_memory()?;
        configure_connection(&conn, false)?;
        apply_migrations(&mut conn, migrations_dir)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn from_connection(conn: Connection) -> Self {
        Self {
            conn: Mutex::new(conn),
        }
    }

    fn guard(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn conn(&self) -> MutexGuard<'_, Connection> {
        self.guard()
    }

    pub fn insert_project(
        &self,
        id: &str,
        name: &str,
        now: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO projects(id, name, status, platforms_json, created_at, updated_at)
             VALUES (?1, ?2, 'draft', '[]', ?3, ?4)",
            params![id, name, ts(now), ts(now)],
        )?;
        Ok(())
    }

    pub fn insert_source(
        &self,
        id: &SourceId,
        name: &str,
        source_type: &str,
        access_mode: &str,
        now: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO sources(id, name, source_type, access_mode, enabled, policy_status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 1, 'approved', ?5, ?6)",
            params![id.as_str(), name, source_type, access_mode, ts(now), ts(now)],
        )?;
        Ok(())
    }

    pub fn insert_policy(&self, policy: &SourcePolicy) -> Result<(), StorageError> {
        let conn = self.guard();
        let p = &policy.permissions;
        let policy_json = serde_json::json!({
            "origin_kind": policy.origin.as_str(),
            "revoked_at": policy.revoked_at.map(ts),
        });
        conn.execute(
            "INSERT INTO source_policies(
                id, source_id, version, policy_json, expires_at, created_at,
                can_display, can_analyze_transiently, can_store_metadata, can_persist_binary,
                can_cache, can_index_text, can_store_derived_summary, can_embed, can_export,
                requires_attribution, retention_ttl_seconds, policy_status
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
            params![
                policy.id.as_str(),
                policy.source_id.as_str(),
                policy.version,
                policy_json.to_string(),
                policy.expires_at.map(ts),
                ts(Utc::now()),
                p.can_display as i64,
                p.can_analyze_transiently as i64,
                p.can_store_metadata as i64,
                p.can_persist_binary as i64,
                p.can_cache as i64,
                p.can_index_text as i64,
                p.can_store_derived_summary as i64,
                p.can_embed as i64,
                p.can_export as i64,
                p.requires_attribution as i64,
                p.retention_ttl_seconds as i64,
                policy.status.as_str(),
            ],
        )?;
        Ok(())
    }

    pub fn insert_asset(&self, asset: &AssetRow) -> Result<(), StorageError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO assets(
                id, sha256, relative_path, mime_type, size_bytes, rights_declaration, policy_status,
                source_id, created_at, origin_kind, rights_state, policy_snapshot_id,
                retention_until, policy_invalidated_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                asset.id.as_str(),
                asset.sha256.as_str(),
                asset.relative_path,
                asset.mime_type,
                asset.size_bytes as i64,
                asset.rights_state,
                "approved",
                asset.source_id.as_ref().map(|s| s.as_str()),
                ts(asset.created_at),
                asset.origin_kind.as_str(),
                asset.rights_state,
                asset.policy_snapshot_id.as_ref().map(|p| p.as_str()),
                asset.retention_until.map(ts),
                asset.policy_invalidated_at.map(ts),
            ],
        )?;
        Ok(())
    }

    pub fn add_lineage_edge(
        &self,
        parent: &AssetId,
        child: &AssetId,
        relation: &str,
        policy: Option<&PolicySnapshotId>,
        now: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        let conn = self.guard();
        let mut nodes: Vec<String> = {
            let mut stmt = conn.prepare("SELECT id FROM assets ORDER BY id")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        if !nodes.iter().any(|n| n == parent.as_str()) {
            nodes.push(parent.as_str().to_string());
        }
        if !nodes.iter().any(|n| n == child.as_str()) {
            nodes.push(child.as_str().to_string());
        }
        let mut edges: Vec<(String, String)> = {
            let mut stmt =
                conn.prepare("SELECT parent_asset_id, child_asset_id FROM asset_lineage_edges")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        edges.push((parent.as_str().to_string(), child.as_str().to_string()));
        validate_acyclic(&nodes, &edges)
            .map_err(|e| StorageError::InvalidMigration(format!("lineage rejected: {e}")))?;
        conn.execute(
            "INSERT INTO asset_lineage_edges(parent_asset_id, child_asset_id, relation, policy_snapshot_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                parent.as_str(),
                child.as_str(),
                relation,
                policy.map(|p| p.as_str()),
                ts(now)
            ],
        )?;
        Ok(())
    }

    pub fn insert_grant(
        &self,
        grant: &Grant,
        issued_by: &str,
        issued_at: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO capability_grants(
                id, subject_type, subject_id, capability, resource_scope, action,
                issued_by, issued_at, expires_at, revoked_at, reason, metadata_json
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,'{}')",
            params![
                grant.id.as_str(),
                grant.subject_type.as_str(),
                grant.subject_id,
                grant.capability,
                grant.resource_scope,
                grant.action,
                issued_by,
                ts(issued_at),
                grant.expires_at.map(ts),
                grant.revoked_at.map(ts),
                "granted for test",
            ],
        )?;
        Ok(())
    }

    pub fn insert_evidence(
        &self,
        id: &str,
        asset_id: &AssetId,
        now: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO evidence(id, claim, source_type, source_ref, captured_at, created_at)
             VALUES (?1, 'seeded claim', 'asset', ?2, ?3, ?4)",
            params![id, asset_id.as_str(), ts(now), ts(now)],
        )?;
        Ok(())
    }

    pub fn insert_workflow_task_raw(
        &self,
        id: &TaskId,
        workflow_run_id: &WorkflowRunId,
        state: WorkflowTaskState,
        input: serde_json::Value,
        now: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO workflow_tasks(id, workflow_run_id, task_key, task_type, state, idempotency_key,
                input_json, available_at, created_at, updated_at)
             VALUES (?1,?2,?3,'test',?4,?5,?6,?7,?7,?7)",
            params![
                id.as_str(),
                workflow_run_id.as_str(),
                format!("key-{id}"),
                state.as_str(),
                format!("idem-{id}"),
                input.to_string(),
                ts(now)
            ],
        )?;
        Ok(())
    }

    pub fn insert_job_raw(
        &self,
        id: &str,
        input: serde_json::Value,
        status: &str,
        now: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO jobs(id, type, payload_json, status, available_at, created_at)
             VALUES (?1, 'test.job', ?2, ?3, ?4, ?4)",
            params![id, input.to_string(), status, ts(now)],
        )?;
        Ok(())
    }

    fn policy_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<PolicyBundle> {
        let policy_json_str: String = row.get(3)?;
        let expires_at: Option<String> = row.get(4)?;
        Ok(PolicyBundle {
            id: row.get(0)?,
            source_id: row.get(1)?,
            version: row.get(2)?,
            policy_json: policy_json_str,
            expires_at,
            created_at: row.get(5)?,
            can_display: row.get::<_, i64>(6)?,
            can_analyze_transiently: row.get(7)?,
            can_store_metadata: row.get(8)?,
            can_persist_binary: row.get(9)?,
            can_cache: row.get(10)?,
            can_index_text: row.get(11)?,
            can_store_derived_summary: row.get(12)?,
            can_embed: row.get(13)?,
            can_export: row.get(14)?,
            requires_attribution: row.get(15)?,
            retention_ttl_seconds: row.get(16)?,
            policy_status: row.get(17)?,
        })
    }

    fn get_policy_inner(
        &self,
        id: &PolicySnapshotId,
    ) -> Result<Option<SourcePolicy>, StorageError> {
        let conn = self.guard();
        let bundle = conn
            .query_row(
                "SELECT id, source_id, version, policy_json, expires_at, created_at,
                        can_display, can_analyze_transiently, can_store_metadata, can_persist_binary,
                        can_cache, can_index_text, can_store_derived_summary, can_embed, can_export,
                        requires_attribution, retention_ttl_seconds, policy_status
                 FROM source_policies WHERE id = ?1",
                params![id.as_str()],
                Self::policy_from_row,
            )
            .optional()?;
        let Some(b) = bundle else { return Ok(None) };
        let extra: serde_json::Value =
            serde_json::from_str(&b.policy_json).unwrap_or(serde_json::Value::Null);
        let origin_str = extra
            .get("origin_kind")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let origin = OriginKind::parse(origin_str).unwrap_or(OriginKind::Unknown);
        let status = PolicyStatus::parse(&b.policy_status).map_err(|e| {
            StorageError::Corrupt(format!("policy status {:?}: {e}", b.policy_status))
        })?;
        let revoked_at = extra
            .get("revoked_at")
            .and_then(|v| v.as_str())
            .map(parse_ts)
            .transpose()?;
        let id = PolicySnapshotId::parse(b.id)
            .map_err(|e| StorageError::Corrupt(format!("policy id: {e}")))?;
        let source_id = SourceId::parse(b.source_id)
            .map_err(|e| StorageError::Corrupt(format!("policy source id: {e}")))?;
        let permissions = OperationFlags {
            can_display: b.can_display != 0,
            can_analyze_transiently: b.can_analyze_transiently != 0,
            can_store_metadata: b.can_store_metadata != 0,
            can_persist_binary: b.can_persist_binary != 0,
            can_cache: b.can_cache != 0,
            can_index_text: b.can_index_text != 0,
            can_store_derived_summary: b.can_store_derived_summary != 0,
            can_embed: b.can_embed != 0,
            can_export: b.can_export != 0,
            requires_attribution: b.requires_attribution != 0,
            retention_ttl_seconds: b.retention_ttl_seconds.max(0) as u64,
        };
        Ok(Some(SourcePolicy {
            id,
            source_id,
            version: b.version,
            origin,
            status,
            permissions,
            expires_at: b.expires_at.map(|s| parse_ts(&s)).transpose()?,
            revoked_at,
        }))
    }

    fn get_asset_rights_inner(
        &self,
        asset_id: &AssetId,
    ) -> Result<Option<AssetRightsRecord>, StorageError> {
        let conn = self.guard();
        let row = conn
            .query_row(
                "SELECT id, policy_snapshot_id, origin_kind, policy_invalidated_at, retention_until
                 FROM assets WHERE id = ?1 AND deleted_at IS NULL",
                params![asset_id.as_str()],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()?;
        let Some((id, policy_id, origin, invalidated, retention)) = row else {
            return Ok(None);
        };
        let asset_id = AssetId::parse(id).map_err(|e| StorageError::Corrupt(e.to_string()))?;
        let policy_snapshot_id = policy_id
            .map(|p| PolicySnapshotId::parse(p).map_err(|e| StorageError::Corrupt(e.to_string())))
            .transpose()?;
        Ok(Some(AssetRightsRecord {
            asset_id,
            policy_snapshot_id,
            origin: OriginKind::parse(&origin)
                .map_err(|e| StorageError::Corrupt(format!("origin: {e}")))?,
            policy_invalidated_at: invalidated.map(|s| parse_ts(&s)).transpose()?,
            retention_until: retention.map(|s| parse_ts(&s)).transpose()?,
        }))
    }

    fn list_grants_inner(
        &self,
        subject_type: SubjectType,
        subject_id: &str,
    ) -> Result<Vec<Grant>, StorageError> {
        let conn = self.guard();
        let mut stmt = conn.prepare(
            "SELECT id, subject_type, subject_id, capability, resource_scope, action, expires_at, revoked_at
             FROM capability_grants WHERE subject_type = ?1 AND subject_id = ?2
             ORDER BY issued_at, id",
        )?;
        let rows = stmt.query_map(params![subject_type.as_str(), subject_id], |row| {
            Ok(GrantRow {
                id: row.get(0)?,
                subject_type: row.get(1)?,
                subject_id: row.get(2)?,
                capability: row.get(3)?,
                resource_scope: row.get(4)?,
                action: row.get(5)?,
                expires_at: row.get(6)?,
                revoked_at: row.get(7)?,
            })
        })?;
        let mut grants = Vec::new();
        for row in rows {
            let r = row?;
            let st = SubjectType::parse(&r.subject_type)
                .map_err(|e| StorageError::Corrupt(format!("grant subject type: {e}")))?;
            grants.push(Grant {
                id: GrantId::parse(r.id).map_err(|e| StorageError::Corrupt(e.to_string()))?,
                subject_type: st,
                subject_id: r.subject_id,
                capability: r.capability,
                resource_scope: r.resource_scope,
                action: r.action,
                expires_at: r.expires_at.map(|s| parse_ts(&s)).transpose()?,
                revoked_at: r.revoked_at.map(|s| parse_ts(&s)).transpose()?,
            });
        }
        Ok(grants)
    }

    fn append_audit_inner(&self, event: &AuditEvent) -> Result<(), StorageError> {
        let conn = self.guard();
        Self::append_audit_conn(&conn, event)
    }

    fn append_audit_conn(conn: &Connection, event: &AuditEvent) -> Result<(), StorageError> {
        conn.execute(
            "INSERT INTO audit_events(id, actor_type, actor_id, action, resource_type, resource_id,
                outcome, reason_code, request_id, payload_redacted_json, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                event.id,
                event.actor_type.as_str(),
                event.actor_id,
                event.action,
                event.resource_type,
                event.resource_id,
                event.outcome,
                event.reason_code,
                event.request_id,
                event.payload_redacted.to_string(),
                ts(event.created_at),
            ],
        )?;
        Ok(())
    }

    fn apply_revocation_inner(
        &self,
        request: &RevocationRequest,
        outbox: &[OutboxDraft],
        audit: &AuditEvent,
    ) -> Result<RevocationOutcome, AppError> {
        let conn = self.guard();
        conn.execute_batch("BEGIN IMMEDIATE").map_err(app_storage)?;
        let result = (|| -> Result<RevocationOutcome, AppError> {
            let exists: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM sources WHERE id = ?1",
                    params![request.source_id.as_str()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(app_storage)?;
            if exists.is_none() {
                return Err(AppError::NotFound(format!("source {}", request.source_id)));
            }
            let now_s = ts(request.now);
            let affected: Vec<String> = {
                let mut stmt = conn
                    .prepare(
                        "WITH RECURSIVE affected(id) AS (
                            SELECT id FROM assets
                            WHERE source_id = ?1
                               OR policy_snapshot_id IN (SELECT id FROM source_policies WHERE source_id = ?1)
                            UNION
                            SELECT e.child_asset_id FROM asset_lineage_edges e
                            JOIN affected a ON e.parent_asset_id = a.id
                         )
                         SELECT id FROM affected ORDER BY id",
                    )
                    .map_err(app_storage)?;
                let rows = stmt
                    .query_map(params![request.source_id.as_str()], |r| {
                        r.get::<_, String>(0)
                    })
                    .map_err(app_storage)?;
                rows.collect::<Result<Vec<_>, _>>().map_err(app_storage)?
            };

            conn.execute(
                "UPDATE source_policies SET policy_status = 'revoked' WHERE source_id = ?1",
                params![request.source_id.as_str()],
            )
            .map_err(app_storage)?;
            conn.execute(
                "UPDATE source_items SET rights_state = 'revoked', policy_invalidated_at = ?1
                 WHERE source_id = ?2",
                params![now_s, request.source_id.as_str()],
            )
            .map_err(app_storage)?;
            for asset_id in &affected {
                conn.execute(
                    "UPDATE assets SET rights_state = 'revoked', policy_status = 'revoked',
                        policy_invalidated_at = ?1 WHERE id = ?2",
                    params![now_s, asset_id],
                )
                .map_err(app_storage)?;
                conn.execute(
                    "UPDATE evidence SET policy_invalidated_at = ?1
                     WHERE source_type = 'asset' AND source_ref = ?2",
                    params![now_s, asset_id],
                )
                .map_err(app_storage)?;
                conn.execute(
                    "UPDATE extraction_observations SET policy_invalidated_at = ?1 WHERE asset_id = ?2",
                    params![now_s, asset_id],
                )
                .map_err(app_storage)?;
                conn.execute(
                    "UPDATE embedding_records SET policy_invalidated_at = ?1
                     WHERE entity_type = 'asset' AND entity_id = ?2",
                    params![now_s, asset_id],
                )
                .map_err(app_storage)?;
                conn.execute(
                    "UPDATE asset_derivatives SET rights_state = 'revoked' WHERE source_asset_id = ?1",
                    params![asset_id],
                )
                .map_err(app_storage)?;
            }
            // Block queued/running workflows and jobs that depend on this source.
            conn.execute(
                "UPDATE workflow_tasks SET state = 'blocked', updated_at = ?1
                     WHERE state IN ('pending','ready','running','waiting_approval')
                       AND json_extract(input_json, '$.source_id') = ?2",
                params![now_s, request.source_id.as_str()],
            )
            .map_err(app_storage)?;
            conn.execute(
                "UPDATE jobs SET status = 'blocked', error_json = ?1
                     WHERE status IN ('queued','running','retrying')
                       AND json_extract(payload_json, '$.source_id') = ?2",
                params![
                    serde_json::json!({"code":"SOURCE_REVOKED"}).to_string(),
                    request.source_id.as_str()
                ],
            )
            .map_err(app_storage)?;

            let mut outbox_ids = Vec::new();
            for event in outbox {
                conn
                    .execute(
                        "INSERT INTO outbox_events(id, aggregate_type, aggregate_id, event_type, dedupe_key,
                            payload_json, status, attempts, available_at, created_at)
                         VALUES (?1,?2,?3,?4,?5,?6,'pending',0,?7,?8)",
                        params![
                            event.id.as_str(),
                            event.aggregate_type,
                            event.aggregate_id,
                            event.event_type,
                            event.dedupe_key,
                            event.payload.to_string(),
                            ts(event.available_at),
                            ts(request.now),
                        ],
                    )
                    .map_err(app_storage)?;
                outbox_ids.push(event.id.clone());
            }
            Self::append_audit_conn(&conn, audit).map_err(AppError::from)?;
            Ok(RevocationOutcome {
                outbox_ids,
                audit_id: audit.id.clone(),
                affected_assets: affected.len(),
            })
        })();
        match &result {
            Ok(_) => {
                conn.execute_batch("COMMIT").map_err(app_storage)?;
                result
            }
            Err(_) => {
                let _ = conn.execute_batch("ROLLBACK");
                result
            }
        }
    }

    fn workflow_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkflowRow> {
        Ok(WorkflowRow {
            id: row.get(0)?,
            project_id: row.get(1)?,
            workflow_type: row.get(2)?,
            current_stage: row.get(3)?,
            status: row.get(4)?,
            context_version: row.get(5)?,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            finished_at: row.get(8)?,
        })
    }

    fn workflow_record(row: WorkflowRow) -> Result<WorkflowRecord, AppError> {
        Ok(WorkflowRecord {
            id: WorkflowRunId::parse(row.id).map_err(|e| app_storage(e))?,
            project_id: di_domain::ProjectId::parse(row.project_id).map_err(app_storage)?,
            workflow_type: row.workflow_type,
            status: row.status,
            current_stage: row.current_stage,
            context_version: row.context_version.max(0) as u32,
            created_at: parse_ts(&row.created_at)?,
            updated_at: parse_ts(&row.updated_at)?,
            finished_at: row.finished_at.map(|s| parse_ts(&s)).transpose()?,
        })
    }

    fn load_workflow(&self, id: &WorkflowRunId) -> Result<Option<WorkflowRecord>, AppError> {
        let conn = self.guard();
        Self::load_workflow_conn(&conn, id)
    }

    fn load_workflow_conn(
        conn: &Connection,
        id: &WorkflowRunId,
    ) -> Result<Option<WorkflowRecord>, AppError> {
        let row = conn
            .query_row(
                "SELECT id, project_id, workflow_type, current_stage, status, context_version,
                        created_at, updated_at, finished_at
                 FROM workflow_runs WHERE id = ?1",
                params![id.as_str()],
                Self::workflow_from_row,
            )
            .optional()
            .map_err(app_storage)?;
        row.map(Self::workflow_record).transpose()
    }

    fn task_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRow> {
        Ok(TaskRow {
            id: row.get(0)?,
            workflow_run_id: row.get(1)?,
            task_key: row.get(2)?,
            task_type: row.get(3)?,
            state: row.get(4)?,
            idempotency_key: row.get(5)?,
            input_json: row.get(6)?,
            output_ref: row.get(7)?,
            attempts: row.get(8)?,
            max_attempts: row.get(9)?,
            available_at: row.get(10)?,
            lease_owner: row.get(11)?,
            lease_expires_at: row.get(12)?,
            error_json: row.get(13)?,
            created_at: row.get(14)?,
            updated_at: row.get(15)?,
        })
    }

    const TASK_COLUMNS: &'static str = "id, workflow_run_id, task_key, task_type, state, idempotency_key, \
        input_json, output_ref, attempts, max_attempts, available_at, lease_owner, lease_expires_at, \
        error_json, created_at, updated_at";

    fn row_to_task(row: TaskRow) -> Result<TaskRecord, AppError> {
        let state = WorkflowTaskState::parse(&row.state).map_err(app_storage)?;
        let input_json = serde_json::from_str(&row.input_json)
            .map_err(|e| AppError::Storage(format!("task input json: {e}")))?;
        let error_json = row
            .error_json
            .map(|s| serde_json::from_str(&s).map_err(|e| AppError::Storage(e.to_string())))
            .transpose()?;
        Ok(TaskRecord {
            id: TaskId::parse(row.id).map_err(app_storage)?,
            workflow_run_id: WorkflowRunId::parse(row.workflow_run_id).map_err(app_storage)?,
            task_key: row.task_key,
            task_type: row.task_type,
            state,
            idempotency_key: IdempotencyKey::parse(row.idempotency_key).map_err(app_storage)?,
            input_json,
            output_ref: row.output_ref,
            attempts: row.attempts.max(0) as u32,
            max_attempts: row.max_attempts.max(0) as u32,
            available_at: parse_ts(&row.available_at)?,
            lease_owner: row.lease_owner,
            lease_expires_at: row.lease_expires_at.map(|s| parse_ts(&s)).transpose()?,
            error_json,
            created_at: parse_ts(&row.created_at)?,
            updated_at: parse_ts(&row.updated_at)?,
        })
    }

    fn load_task(&self, id: &TaskId) -> Result<Option<TaskRecord>, AppError> {
        let conn = self.guard();
        Self::load_task_conn(&conn, id)
    }

    fn load_task_conn(conn: &Connection, id: &TaskId) -> Result<Option<TaskRecord>, AppError> {
        let row = conn
            .query_row(
                &format!(
                    "SELECT {} FROM workflow_tasks WHERE id = ?1",
                    Self::TASK_COLUMNS
                ),
                params![id.as_str()],
                Self::task_from_row,
            )
            .optional()
            .map_err(app_storage)?;
        row.map(Self::row_to_task).transpose()
    }

    fn load_outbox(&self, id: &OutboxEventId) -> Result<Option<OutboxRecord>, AppError> {
        let conn = self.guard();
        Self::load_outbox_conn(&conn, id)
    }

    fn load_outbox_conn(
        conn: &Connection,
        id: &OutboxEventId,
    ) -> Result<Option<OutboxRecord>, AppError> {
        let row = conn
            .query_row(
                "SELECT id, aggregate_type, aggregate_id, event_type, dedupe_key, payload_json,
                        status, attempts, available_at, lease_owner, lease_expires_at, last_error_code,
                        created_at, delivered_at
                 FROM outbox_events WHERE id = ?1",
                params![id.as_str()],
                Self::outbox_row,
            )
            .optional().map_err(app_storage)?;
        row.map(Self::outbox_to_record).transpose()
    }

    fn outbox_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<OutboxRow> {
        Ok(OutboxRow {
            id: row.get(0)?,
            aggregate_type: row.get(1)?,
            aggregate_id: row.get(2)?,
            event_type: row.get(3)?,
            dedupe_key: row.get(4)?,
            payload_json: row.get(5)?,
            status: row.get(6)?,
            attempts: row.get(7)?,
            available_at: row.get(8)?,
            lease_owner: row.get(9)?,
            lease_expires_at: row.get(10)?,
            last_error_code: row.get(11)?,
            created_at: row.get(12)?,
            delivered_at: row.get(13)?,
        })
    }

    fn outbox_to_record(row: OutboxRow) -> Result<OutboxRecord, AppError> {
        Ok(OutboxRecord {
            id: OutboxEventId::parse(row.id).map_err(app_storage)?,
            aggregate_type: row.aggregate_type,
            aggregate_id: row.aggregate_id,
            event_type: row.event_type,
            dedupe_key: row.dedupe_key,
            payload: serde_json::from_str(&row.payload_json)
                .map_err(|e| AppError::Storage(format!("outbox payload: {e}")))?,
            status: row.status,
            attempts: row.attempts.max(0) as u32,
            available_at: parse_ts(&row.available_at)?,
            lease_owner: row.lease_owner,
            lease_expires_at: row.lease_expires_at.map(|s| parse_ts(&s)).transpose()?,
            last_error_code: row.last_error_code,
            created_at: parse_ts(&row.created_at)?,
            delivered_at: row.delivered_at.map(|s| parse_ts(&s)).transpose()?,
        })
    }
}

struct PolicyBundle {
    id: String,
    source_id: String,
    version: String,
    policy_json: String,
    expires_at: Option<String>,
    created_at: String,
    can_display: i64,
    can_analyze_transiently: i64,
    can_store_metadata: i64,
    can_persist_binary: i64,
    can_cache: i64,
    can_index_text: i64,
    can_store_derived_summary: i64,
    can_embed: i64,
    can_export: i64,
    requires_attribution: i64,
    retention_ttl_seconds: i64,
    policy_status: String,
}

struct GrantRow {
    id: String,
    subject_type: String,
    subject_id: String,
    capability: String,
    resource_scope: String,
    action: String,
    expires_at: Option<String>,
    revoked_at: Option<String>,
}

struct WorkflowRow {
    id: String,
    project_id: String,
    workflow_type: String,
    current_stage: String,
    status: String,
    context_version: i64,
    created_at: String,
    updated_at: String,
    finished_at: Option<String>,
}

struct TaskRow {
    id: String,
    workflow_run_id: String,
    task_key: String,
    task_type: String,
    state: String,
    idempotency_key: String,
    input_json: String,
    output_ref: Option<String>,
    attempts: i64,
    max_attempts: i64,
    available_at: String,
    lease_owner: Option<String>,
    lease_expires_at: Option<String>,
    error_json: Option<String>,
    created_at: String,
    updated_at: String,
}

struct OutboxRow {
    id: String,
    aggregate_type: String,
    aggregate_id: String,
    event_type: String,
    dedupe_key: String,
    payload_json: String,
    status: String,
    attempts: i64,
    available_at: String,
    lease_owner: Option<String>,
    lease_expires_at: Option<String>,
    last_error_code: Option<String>,
    created_at: String,
    delivered_at: Option<String>,
}

impl RightsPort for SqliteStore {
    fn get_policy(&self, id: &PolicySnapshotId) -> Result<Option<SourcePolicy>, AppError> {
        Ok(self.get_policy_inner(id)?)
    }

    fn get_asset_rights(&self, asset_id: &AssetId) -> Result<Option<AssetRightsRecord>, AppError> {
        Ok(self.get_asset_rights_inner(asset_id)?)
    }

    fn get_asset_parents(&self, asset_id: &AssetId) -> Result<Vec<AssetId>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare("SELECT parent_asset_id FROM asset_lineage_edges WHERE child_asset_id = ?1 ORDER BY parent_asset_id")
            .map_err(app_storage)?;
        let rows = stmt
            .query_map(params![asset_id.as_str()], |r| r.get::<_, String>(0))
            .map_err(app_storage)?;
        let mut out = Vec::new();
        for row in rows {
            let id = row.map_err(app_storage)?;
            out.push(AssetId::parse(id).map_err(app_storage)?);
        }
        Ok(out)
    }

    fn list_grants(
        &self,
        subject_type: SubjectType,
        subject_id: &str,
    ) -> Result<Vec<Grant>, AppError> {
        Ok(self.list_grants_inner(subject_type, subject_id)?)
    }

    fn append_audit(&self, event: &AuditEvent) -> Result<(), AppError> {
        Ok(self.append_audit_inner(event)?)
    }

    fn apply_source_revocation(
        &self,
        request: &RevocationRequest,
        outbox: &[OutboxDraft],
        audit: &AuditEvent,
    ) -> Result<RevocationOutcome, AppError> {
        self.apply_revocation_inner(request, outbox, audit)
    }
}

impl JobPort for SqliteStore {
    fn create_workflow(
        &self,
        draft: &WorkflowDraft,
        now: DateTime<Utc>,
        outbox: &[OutboxDraft],
    ) -> Result<WorkflowRecord, AppError> {
        let conn = self.guard();
        let nodes: Vec<String> = draft
            .tasks
            .iter()
            .map(|t| t.id.as_str().to_string())
            .collect();
        if nodes.is_empty() {
            return Err(AppError::Validation("workflow has no tasks".into()));
        }
        let unique_nodes: HashSet<&String> = nodes.iter().collect();
        if unique_nodes.len() != nodes.len() {
            return Err(AppError::Validation("duplicate task id".into()));
        }
        let edges: Vec<(String, String)> = draft
            .edges
            .iter()
            .map(|(a, b)| (a.as_str().to_string(), b.as_str().to_string()))
            .collect();
        validate_acyclic(&nodes, &edges)?;
        let mut keys = HashSet::new();
        let mut idem = HashSet::new();
        for task in &draft.tasks {
            if !keys.insert(task.task_key.clone()) {
                return Err(AppError::Validation(format!(
                    "duplicate task key {}",
                    task.task_key
                )));
            }
            if !idem.insert(task.idempotency_key.as_str().to_string()) {
                return Err(AppError::Validation(format!(
                    "duplicate idempotency key {}",
                    task.idempotency_key
                )));
            }
        }
        conn.execute_batch("BEGIN IMMEDIATE").map_err(app_storage)?;
        let result = (|| -> Result<WorkflowRecord, AppError> {
            let now_s = ts(now);
            conn
                .execute(
                    "INSERT INTO workflow_runs(id, project_id, workflow_type, current_stage, status, context_version,
                        checkpoint_json, created_at, updated_at)
                     VALUES (?1,?2,?3,'created','active',1,'{}',?4,?4)",
                    params![
                        draft.id.as_str(),
                        draft.project_id.as_str(),
                        draft.workflow_type,
                        now_s
                    ],
                )
                .map_err(|e| match &e {
                    rusqlite::Error::SqliteFailure(err, _) if err.code == rusqlite::ErrorCode::ConstraintViolation => {
                        AppError::Conflict(format!("workflow constraint: {e}"))
                    }
                    _ => app_storage(e),
                })?;
            let mut indegree: HashMap<&str, usize> = draft
                .tasks
                .iter()
                .map(|t| (t.id.as_str(), 0usize))
                .collect();
            for (_, succ) in &draft.edges {
                *indegree.entry(succ.as_str()).or_insert(0) += 1;
            }
            for task in &draft.tasks {
                let initial = if *indegree.get(task.id.as_str()).unwrap_or(&0) == 0 {
                    WorkflowTaskState::Ready
                } else {
                    WorkflowTaskState::Pending
                };
                conn
                    .execute(
                        "INSERT INTO workflow_tasks(id, workflow_run_id, task_key, task_type, state,
                            idempotency_key, input_json, attempts, max_attempts, available_at, created_at, updated_at)
                         VALUES (?1,?2,?3,?4,?5,?6,?7,0,?8,?9,?9,?9)",
                        params![
                            task.id.as_str(),
                            draft.id.as_str(),
                            task.task_key,
                            task.task_type,
                            initial.as_str(),
                            task.idempotency_key.as_str(),
                            task.input_json.to_string(),
                            task.max_attempts.max(1) as i64,
                            now_s,
                        ],
                    )
                    .map_err(app_storage)?;
            }
            for (pred, succ) in &draft.edges {
                conn
                    .execute(
                        "INSERT INTO workflow_task_edges(workflow_run_id, predecessor_task_id, successor_task_id)
                         VALUES (?1,?2,?3)",
                        params![draft.id.as_str(), pred.as_str(), succ.as_str()],
                    )
                    .map_err(|e| match e {
                        rusqlite::Error::SqliteFailure(ref err, _)
                            if err.code == rusqlite::ErrorCode::ConstraintViolation =>
                        {
                            AppError::Conflict(format!("edge constraint: {e}"))
                        }
                        _ => app_storage(e),
                    })?;
            }
            for event in outbox {
                Self::insert_outbox_conn(&conn, event, now).map_err(AppError::from)?;
            }
            Self::load_workflow_conn(&conn, &draft.id)?
                .ok_or_else(|| AppError::Storage("workflow vanished after insert".into()))
        })();
        match &result {
            Ok(_) => conn.execute_batch("COMMIT").map_err(app_storage)?,
            Err(_) => {
                let _ = conn.execute_batch("ROLLBACK");
            }
        }
        result
    }

    fn get_workflow(&self, id: &WorkflowRunId) -> Result<Option<WorkflowRecord>, AppError> {
        self.load_workflow(id)
    }

    fn list_tasks(&self, workflow_run_id: &WorkflowRunId) -> Result<Vec<TaskRecord>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {} FROM workflow_tasks WHERE workflow_run_id = ?1 ORDER BY created_at, id",
                Self::TASK_COLUMNS
            ))
            .map_err(app_storage)?;
        let rows = stmt
            .query_map(params![workflow_run_id.as_str()], Self::task_from_row)
            .map_err(app_storage)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(Self::row_to_task(row.map_err(app_storage)?)?);
        }
        Ok(out)
    }

    fn get_task(&self, id: &TaskId) -> Result<Option<TaskRecord>, AppError> {
        self.load_task(id)
    }

    fn claim_task(
        &self,
        owner: &str,
        now: DateTime<Utc>,
        lease_seconds: i64,
        retry_base_seconds: i64,
        retry_max_seconds: i64,
    ) -> Result<Option<TaskRecord>, AppError> {
        let conn = self.guard();
        conn.execute_batch("BEGIN IMMEDIATE").map_err(app_storage)?;
        let result = (|| -> Result<Option<TaskRecord>, AppError> {
            // Recover expired leases before claiming fresh work.
            let expired: Vec<(String, String, i64, i64, String)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, state, attempts, max_attempts, lease_expires_at
                         FROM workflow_tasks
                         WHERE state = 'running' AND lease_expires_at IS NOT NULL AND lease_expires_at <= ?1",
                    )
                    .map_err(app_storage)?;
                let rows = stmt
                    .query_map(params![ts(now)], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                        ))
                    })
                    .map_err(app_storage)?;
                rows.collect::<Result<Vec<_>, _>>().map_err(app_storage)?
            };
            for (id, _state, attempts, max_attempts, _lease) in expired {
                if attempts >= max_attempts {
                    conn.execute(
                        "UPDATE workflow_tasks SET state = 'failed', lease_owner = NULL,
                                lease_expires_at = NULL, error_json = ?1, updated_at = ?2
                             WHERE id = ?3 AND state = 'running'",
                        params![
                            serde_json::json!({"code":"LEASE_EXPIRED","retryable":false})
                                .to_string(),
                            ts(now),
                            id
                        ],
                    )
                    .map_err(app_storage)?;
                } else {
                    let backoff = backoff_seconds(
                        attempts.max(1) as u32,
                        retry_base_seconds,
                        retry_max_seconds,
                    );
                    let available = ts(now + Duration::seconds(backoff.max(0)));
                    conn.execute(
                        "UPDATE workflow_tasks SET state = 'ready', lease_owner = NULL,
                                lease_expires_at = NULL, available_at = ?1, updated_at = ?2
                             WHERE id = ?3 AND state = 'running'",
                        params![available, ts(now), id],
                    )
                    .map_err(app_storage)?;
                }
            }
            let candidate: Option<String> = conn
                .query_row(
                    "SELECT id FROM workflow_tasks
                     WHERE state = 'ready' AND available_at <= ?1
                     ORDER BY available_at, created_at, id LIMIT 1",
                    params![ts(now)],
                    |r| r.get(0),
                )
                .optional()
                .map_err(app_storage)?;
            let Some(candidate) = candidate else {
                return Ok(None);
            };
            let lease_until = ts(now + Duration::seconds(lease_seconds.max(1)));
            let changed = conn
                .execute(
                    "UPDATE workflow_tasks SET state = 'running', lease_owner = ?1,
                        lease_expires_at = ?2, attempts = attempts + 1, updated_at = ?3
                     WHERE id = ?4 AND state = 'ready'",
                    params![owner, lease_until, ts(now), candidate],
                )
                .map_err(app_storage)?;
            if changed != 1 {
                return Ok(None);
            }
            let task_id = TaskId::parse(candidate).map_err(app_storage)?;
            Self::load_task_conn(&conn, &task_id)
        })();
        match &result {
            Ok(_) => conn.execute_batch("COMMIT").map_err(app_storage)?,
            Err(_) => {
                let _ = conn.execute_batch("ROLLBACK");
            }
        }
        result
    }

    fn transition_task(
        &self,
        id: &TaskId,
        expected_from: WorkflowTaskState,
        to: WorkflowTaskState,
        now: DateTime<Utc>,
        update: TaskUpdate,
        outbox: &[OutboxDraft],
    ) -> Result<TaskRecord, AppError> {
        let conn = self.guard();
        conn.execute_batch("BEGIN IMMEDIATE").map_err(app_storage)?;
        let result = (|| -> Result<TaskRecord, AppError> {
            let current = Self::load_task_conn(&conn, id)?
                .ok_or_else(|| AppError::NotFound(format!("task {id}")))?;
            if current.state != expected_from {
                return Err(AppError::Conflict(format!(
                    "task state changed: expected {}, found {}",
                    expected_from.as_str(),
                    current.state.as_str()
                )));
            }
            current.state.validate_transition(to)?;
            let changed = conn
                .execute(
                    "UPDATE workflow_tasks SET state = ?1, output_ref = ?2, error_json = ?3,
                        lease_owner = NULL, lease_expires_at = NULL, updated_at = ?4
                     WHERE id = ?5 AND state = ?6",
                    params![
                        to.as_str(),
                        update.output_ref,
                        update.error_json.map(|v| v.to_string()),
                        ts(now),
                        id.as_str(),
                        expected_from.as_str(),
                    ],
                )
                .map_err(app_storage)?;
            if changed != 1 {
                return Err(AppError::Conflict("task state changed concurrently".into()));
            }
            if to == WorkflowTaskState::Succeeded {
                let successors: Vec<String> = {
                    let mut stmt = conn
                        .prepare(
                            "SELECT successor_task_id FROM workflow_task_edges
                             WHERE workflow_run_id = ?1 AND predecessor_task_id = ?2 ORDER BY successor_task_id",
                        )
                        .map_err(app_storage)?;
                    let rows = stmt
                        .query_map(
                            params![current.workflow_run_id.as_str(), id.as_str()],
                            |r| r.get(0),
                        )
                        .map_err(app_storage)?;
                    rows.collect::<Result<Vec<_>, _>>().map_err(app_storage)?
                };
                for succ in successors {
                    let ready: i64 = conn
                        .query_row(
                            "SELECT CASE WHEN NOT EXISTS (
                                SELECT 1 FROM workflow_task_edges e
                                JOIN workflow_tasks t ON t.id = e.predecessor_task_id
                                WHERE e.successor_task_id = ?1 AND t.state <> 'succeeded'
                             ) THEN 1 ELSE 0 END",
                            params![succ],
                            |r| r.get(0),
                        )
                        .map_err(app_storage)?;
                    if ready == 1 {
                        conn
                            .execute(
                                "UPDATE workflow_tasks SET state = 'ready', available_at = ?1, updated_at = ?1
                                 WHERE id = ?2 AND state = 'pending'",
                                params![ts(now), succ],
                            )
                            .map_err(app_storage)?;
                    }
                }
            }
            for event in outbox {
                Self::insert_outbox_conn(&conn, event, now).map_err(AppError::from)?;
            }
            Self::load_task_conn(&conn, id)?
                .ok_or_else(|| AppError::Storage("task vanished".into()))
        })();
        match &result {
            Ok(_) => conn.execute_batch("COMMIT").map_err(app_storage)?,
            Err(_) => {
                let _ = conn.execute_batch("ROLLBACK");
            }
        }
        result
    }

    fn retry_task(
        &self,
        id: &TaskId,
        owner: &str,
        now: DateTime<Utc>,
        retry_base_seconds: i64,
        retry_max_seconds: i64,
        error_code: &str,
    ) -> Result<TaskRecord, AppError> {
        let conn = self.guard();
        conn.execute_batch("BEGIN IMMEDIATE").map_err(app_storage)?;
        let result = (|| -> Result<TaskRecord, AppError> {
            let current = Self::load_task_conn(&conn, id)?
                .ok_or_else(|| AppError::NotFound(format!("task {id}")))?;
            if current.state != WorkflowTaskState::Running {
                return Err(AppError::Conflict(format!(
                    "task is not running: {}",
                    current.state.as_str()
                )));
            }
            if current.lease_owner.as_deref() != Some(owner) {
                return Err(AppError::Conflict(
                    "task lease is owned by another worker".into(),
                ));
            }
            if current.lease_expires_at.map(|e| e <= now).unwrap_or(true) {
                return Err(AppError::Conflict("task lease expired".into()));
            }
            current
                .state
                .validate_transition(WorkflowTaskState::Failed)?;
            let error_json = serde_json::json!({"code": error_code}).to_string();
            if current.attempts >= current.max_attempts {
                conn.execute(
                    "UPDATE workflow_tasks SET state = 'failed', lease_owner = NULL,
                        lease_expires_at = NULL, error_json = ?1, updated_at = ?2
                     WHERE id = ?3 AND state = 'running' AND lease_owner = ?4",
                    params![error_json, ts(now), id.as_str(), owner],
                )
                .map_err(app_storage)?;
            } else {
                WorkflowTaskState::Failed.validate_transition(WorkflowTaskState::Ready)?;
                let backoff = backoff_seconds(
                    current.attempts.max(1),
                    retry_base_seconds,
                    retry_max_seconds,
                );
                let available = ts(now + Duration::seconds(backoff.max(0)));
                conn.execute(
                    "UPDATE workflow_tasks SET state = 'ready', lease_owner = NULL,
                        lease_expires_at = NULL, available_at = ?1, error_json = ?2, updated_at = ?3
                     WHERE id = ?4 AND state = 'running' AND lease_owner = ?5",
                    params![available, error_json, ts(now), id.as_str(), owner],
                )
                .map_err(app_storage)?;
            }
            Self::load_task_conn(&conn, id)?
                .ok_or_else(|| AppError::Storage("task vanished".into()))
        })();
        match &result {
            Ok(_) => conn.execute_batch("COMMIT").map_err(app_storage)?,
            Err(_) => {
                let _ = conn.execute_batch("ROLLBACK");
            }
        }
        result
    }

    fn request_cancel(
        &self,
        id: &TaskId,
        now: DateTime<Utc>,
        outbox: &[OutboxDraft],
    ) -> Result<TaskRecord, AppError> {
        let conn = self.guard();
        conn.execute_batch("BEGIN IMMEDIATE").map_err(app_storage)?;
        let result = (|| -> Result<TaskRecord, AppError> {
            let current = Self::load_task_conn(&conn, id)?
                .ok_or_else(|| AppError::NotFound(format!("task {id}")))?;
            if current.state == WorkflowTaskState::Pending
                || current.state == WorkflowTaskState::Ready
                || current.state == WorkflowTaskState::WaitingApproval
                || current.state == WorkflowTaskState::Blocked
                || current.state == WorkflowTaskState::Failed
            {
                current
                    .state
                    .validate_transition(WorkflowTaskState::Cancelled)?;
            } else if current.state == WorkflowTaskState::Running {
                current
                    .state
                    .validate_transition(WorkflowTaskState::Cancelled)?;
            } else {
                return Err(AppError::Conflict(format!(
                    "cannot cancel terminal task in state {}",
                    current.state.as_str()
                )));
            }
            let changed = conn
                .execute(
                    "UPDATE workflow_tasks SET state = 'cancelled', lease_owner = NULL,
                        lease_expires_at = NULL, updated_at = ?1
                     WHERE id = ?2 AND state = ?3",
                    params![ts(now), id.as_str(), current.state.as_str()],
                )
                .map_err(app_storage)?;
            if changed != 1 {
                return Err(AppError::Conflict("task state changed concurrently".into()));
            }
            for event in outbox {
                Self::insert_outbox_conn(&conn, event, now).map_err(AppError::from)?;
            }
            Self::load_task_conn(&conn, id)?
                .ok_or_else(|| AppError::Storage("task vanished".into()))
        })();
        match &result {
            Ok(_) => conn.execute_batch("COMMIT").map_err(app_storage)?,
            Err(_) => {
                let _ = conn.execute_batch("ROLLBACK");
            }
        }
        result
    }

    fn claim_outbox(
        &self,
        owner: &str,
        now: DateTime<Utc>,
        lease_seconds: i64,
    ) -> Result<Option<OutboxRecord>, AppError> {
        let conn = self.guard();
        conn.execute_batch("BEGIN IMMEDIATE").map_err(app_storage)?;
        let result = (|| -> Result<Option<OutboxRecord>, AppError> {
            let candidate: Option<(String, i64)> = conn
                .query_row(
                    "SELECT id, attempts FROM outbox_events
                     WHERE (status = 'pending' AND available_at <= ?1)
                        OR (status = 'leased' AND lease_expires_at IS NOT NULL AND lease_expires_at <= ?1)
                     ORDER BY available_at, created_at, id LIMIT 1",
                    params![ts(now)],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(app_storage)?;
            let Some((id, attempts)) = candidate else {
                return Ok(None);
            };
            let lease_until = ts(now + Duration::seconds(lease_seconds.max(1)));
            let changed = conn
                .execute(
                    "UPDATE outbox_events SET status = 'leased', lease_owner = ?1, lease_expires_at = ?2,
                        attempts = attempts + 1
                     WHERE id = ?3 AND (
                        (status = 'pending' AND available_at <= ?4)
                        OR (status = 'leased' AND lease_expires_at IS NOT NULL AND lease_expires_at <= ?4)
                     )",
                    params![owner, lease_until, id, ts(now)],
                )
                .map_err(app_storage)?;
            if changed != 1 {
                return Ok(None);
            }
            let _ = attempts;
            let event_id = OutboxEventId::parse(id).map_err(app_storage)?;
            Self::load_outbox_conn(&conn, &event_id)
        })();
        match &result {
            Ok(_) => conn.execute_batch("COMMIT").map_err(app_storage)?,
            Err(_) => {
                let _ = conn.execute_batch("ROLLBACK");
            }
        }
        result
    }

    fn finish_outbox_delivered(
        &self,
        id: &OutboxEventId,
        owner: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute_batch("BEGIN IMMEDIATE").map_err(app_storage)?;
        let result = (|| -> Result<(), AppError> {
            let changed = conn
                .execute(
                    "UPDATE outbox_events SET status = 'delivered', delivered_at = ?1,
                        lease_owner = NULL, lease_expires_at = NULL
                     WHERE id = ?2 AND status = 'leased' AND lease_owner = ?3",
                    params![ts(now), id.as_str(), owner],
                )
                .map_err(app_storage)?;
            if changed != 1 {
                return Err(AppError::Conflict(format!(
                    "outbox event {id} is not owned by {owner}"
                )));
            }
            Ok(())
        })();
        match &result {
            Ok(_) => conn.execute_batch("COMMIT").map_err(app_storage)?,
            Err(_) => {
                let _ = conn.execute_batch("ROLLBACK");
            }
        }
        result
    }

    fn finish_outbox_retry(
        &self,
        id: &OutboxEventId,
        owner: &str,
        now: DateTime<Utc>,
        retry_at: DateTime<Utc>,
        error_code: &str,
    ) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute_batch("BEGIN IMMEDIATE").map_err(app_storage)?;
        let result = (|| -> Result<(), AppError> {
            let changed = conn
                .execute(
                    "UPDATE outbox_events SET status = 'pending', available_at = ?1,
                        lease_owner = NULL, lease_expires_at = NULL, last_error_code = ?2
                     WHERE id = ?3 AND status = 'leased' AND lease_owner = ?4",
                    params![ts(retry_at), error_code, id.as_str(), owner],
                )
                .map_err(app_storage)?;
            if changed != 1 {
                return Err(AppError::Conflict(format!(
                    "outbox event {id} is not owned by {owner}"
                )));
            }
            let _ = now;
            Ok(())
        })();
        match &result {
            Ok(_) => conn.execute_batch("COMMIT").map_err(app_storage)?,
            Err(_) => {
                let _ = conn.execute_batch("ROLLBACK");
            }
        }
        result
    }

    fn outbox_event(&self, id: &OutboxEventId) -> Result<Option<OutboxRecord>, AppError> {
        self.load_outbox(id)
    }

    fn mark_inbox_once(
        &self,
        consumer: &str,
        event_id: &OutboxEventId,
        now: DateTime<Utc>,
    ) -> Result<bool, AppError> {
        let conn = self.guard();
        let scope = format!("outbox-inbox:{consumer}");
        let request_hash = sha256_hex(event_id.as_str().as_bytes());
        let id = format!("inbox-{request_hash}-{}", {
            // deterministic per consumer+event and unique with UNIQUE(scope, idempotency_key)
            consumer.len()
        });
        let changed = conn
            .execute(
                "INSERT OR IGNORE INTO idempotency_records(
                    id, scope, idempotency_key, request_hash, contract_version, status, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, 'outbox-v1', 'succeeded', ?5, ?5)",
                params![id, scope, event_id.as_str(), request_hash, ts(now)],
            )
            .map_err(app_storage)?;
        Ok(changed == 1)
    }

    fn inbox_contains(&self, consumer: &str, event_id: &OutboxEventId) -> Result<bool, AppError> {
        let conn = self.guard();
        let scope = format!("outbox-inbox:{consumer}");
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM idempotency_records WHERE scope = ?1 AND idempotency_key = ?2",
                params![scope, event_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(app_storage)?;
        Ok(exists.is_some())
    }
}

impl SqliteStore {
    fn insert_outbox(
        &self,
        event: &OutboxDraft,
        created_at: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        let conn = self.guard();
        Self::insert_outbox_conn(&conn, event, created_at)
    }

    fn insert_outbox_conn(
        conn: &Connection,
        event: &OutboxDraft,
        created_at: DateTime<Utc>,
    ) -> Result<(), StorageError> {
        conn.execute(
            "INSERT INTO outbox_events(id, aggregate_type, aggregate_id, event_type, dedupe_key,
                payload_json, status, attempts, available_at, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,'pending',0,?7,?8)",
            params![
                event.id.as_str(),
                event.aggregate_type,
                event.aggregate_id,
                event.event_type,
                event.dedupe_key,
                event.payload.to_string(),
                ts(event.available_at),
                ts(created_at),
            ],
        )?;
        Ok(())
    }
}

/// Minimal idempotency record helpers used by tests and adapters.
impl SqliteStore {
    pub fn idempotency_record(
        &self,
        scope: &str,
        key: &IdempotencyKey,
    ) -> Result<Option<IdempotencyRecord>, StorageError> {
        let conn = self.guard();
        let row = conn
            .query_row(
                "SELECT id, scope, idempotency_key, request_hash, contract_version, status,
                        response_json, created_at, updated_at, expires_at
                 FROM idempotency_records WHERE scope = ?1 AND idempotency_key = ?2",
                params![scope, key.as_str()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, Option<String>>(9)?,
                    ))
                },
            )
            .optional()?;
        let Some((
            id,
            scope,
            key,
            hash,
            contract_version,
            status,
            response,
            created,
            updated,
            expires,
        )) = row
        else {
            return Ok(None);
        };
        Ok(Some(IdempotencyRecord {
            id,
            scope,
            key: IdempotencyKey::parse(key).map_err(|e| StorageError::Corrupt(e.to_string()))?,
            request_hash: Sha256Digest::parse(hash)
                .map_err(|e| StorageError::Corrupt(e.to_string()))?,
            contract_version,
            status,
            response_json: response
                .map(|s| serde_json::from_str(&s))
                .transpose()
                .map_err(|e| StorageError::Corrupt(e.to_string()))?,
            created_at: parse_ts(&created)?,
            updated_at: parse_ts(&updated)?,
            expires_at: expires.map(|s| parse_ts(&s)).transpose()?,
        }))
    }
}

impl RightsPort for &SqliteStore {
    fn get_policy(&self, id: &PolicySnapshotId) -> Result<Option<SourcePolicy>, AppError> {
        (*self).get_policy(id)
    }
    fn get_asset_rights(&self, asset_id: &AssetId) -> Result<Option<AssetRightsRecord>, AppError> {
        (*self).get_asset_rights(asset_id)
    }
    fn get_asset_parents(&self, asset_id: &AssetId) -> Result<Vec<AssetId>, AppError> {
        (*self).get_asset_parents(asset_id)
    }
    fn list_grants(
        &self,
        subject_type: SubjectType,
        subject_id: &str,
    ) -> Result<Vec<Grant>, AppError> {
        (*self).list_grants(subject_type, subject_id)
    }
    fn append_audit(&self, event: &AuditEvent) -> Result<(), AppError> {
        (*self).append_audit(event)
    }
    fn apply_source_revocation(
        &self,
        request: &RevocationRequest,
        outbox: &[OutboxDraft],
        audit: &AuditEvent,
    ) -> Result<RevocationOutcome, AppError> {
        (*self).apply_source_revocation(request, outbox, audit)
    }
}
