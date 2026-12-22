use chrono::{DateTime, Duration, Utc};
use di_application::{AppError, Application, FixedClock, RightsPort};
use di_domain::{
    AssetId, Grant, GrantId, Operation, OperationFlags, OriginKind, PolicySnapshotId, PolicyStatus,
    Sha256Digest, SourceId, SourcePolicy, SubjectType,
};
use di_storage::{
    apply_migrations, apply_migrations_until, backup_database, configure_connection,
    SingleWriterLock, SqliteStore, StorageError,
};
use rusqlite::{params, Connection};
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

fn ts(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

fn hash(ch: char) -> Sha256Digest {
    Sha256Digest::parse(ch.to_string().repeat(64)).unwrap()
}

fn id<T: std::str::FromStr<Err = di_domain::DomainError>>(v: &str) -> T {
    v.parse().unwrap()
}

fn flags(display: bool, embed: bool, metadata: bool) -> OperationFlags {
    OperationFlags {
        can_display: display,
        can_embed: embed,
        can_store_metadata: metadata,
        ..Default::default()
    }
}

#[test]
fn v4_fixture_upgrades_through_003_and_004_with_legacy_lineage() {
    let dir = tempdir().unwrap();
    let mut conn = Connection::open(dir.path().join("fixture.sqlite")).unwrap();
    configure_connection(&conn, false).unwrap();
    apply_migrations_until(&mut conn, &migrations_dir(), Some(2)).unwrap();
    // Seed a V4-shaped source, policy and asset pair with legacy derived_from linkage.
    conn.execute_batch(
        "INSERT INTO sources(id,name,source_type,access_mode,enabled,policy_status,created_at,updated_at)
         VALUES ('source-legacy','Legacy','folder','reference',1,'approved','2025-01-01T00:00:00Z','2025-01-01T00:00:00Z');
         INSERT INTO source_policies(id,source_id,version,policy_json,created_at)
         VALUES ('policy-legacy','source-legacy','v1','{}','2025-01-01T00:00:00Z');",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO assets(id,sha256,relative_path,mime_type,size_bytes,rights_declaration,policy_status,source_id,created_at)
         VALUES ('asset-parent',?1,'a.png','image/png',10,'approved','approved','source-legacy','2025-01-01T00:00:00Z')",
        params![hash('a').as_str()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO assets(id,sha256,relative_path,mime_type,size_bytes,rights_declaration,policy_status,source_id,derived_from_asset_id,created_at)
         VALUES ('asset-child',?1,'b.png','image/png',11,'reviewed','pending_review','source-legacy','asset-parent','2025-01-01T00:00:00Z')",
        params![hash('b').as_str()],
    )
    .unwrap();

    let applied = apply_migrations(&mut conn, &migrations_dir()).unwrap();
    let versions: Vec<u32> = applied.iter().map(|m| m.version).collect();
    assert_eq!(versions, vec![3, 4, 6, 7, 8, 9, 10]);

    let (origin, rights_state, legacy, policy_status): (String, String, Option<String>, String) =
        conn.query_row(
            "SELECT origin_kind, rights_state, legacy_rights_declaration, policy_status
             FROM assets WHERE id='asset-child'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(origin, "unknown");
    assert_eq!(rights_state, "unknown");
    assert_eq!(legacy.as_deref(), Some("reviewed"));
    assert_eq!(policy_status, "pending_review");

    let lineage: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM asset_lineage_edges
             WHERE parent_asset_id='asset-parent' AND child_asset_id='asset-child' AND relation='derived_from'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(lineage, 1);

    let migrated_policy_status: String = conn
        .query_row(
            "SELECT policy_status FROM source_policies WHERE id='policy-legacy'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(migrated_policy_status, "pending_review");
}

#[test]
fn changed_migration_is_rejected_by_checksum() {
    let tmp = tempdir().unwrap();
    let copy_dir = tmp.path().join("migrations");
    fs::create_dir_all(&copy_dir).unwrap();
    for entry in fs::read_dir(migrations_dir()).unwrap() {
        let p = entry.unwrap().path();
        fs::copy(&p, copy_dir.join(p.file_name().unwrap())).unwrap();
    }
    let db = tmp.path().join("db.sqlite");
    let mut conn = Connection::open(&db).unwrap();
    configure_connection(&conn, false).unwrap();
    apply_migrations(&mut conn, &copy_dir).unwrap();

    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(copy_dir.join("001_initial.sql"))
        .unwrap();
    use std::io::Write;
    writeln!(file, "-- tampered").unwrap();
    let err = apply_migrations(&mut conn, &copy_dir).unwrap_err();
    match err {
        StorageError::ChecksumMismatch { version, .. } => assert_eq!(version, 1),
        other => panic!("expected checksum mismatch, got {other}"),
    }
}

#[test]
fn failed_migration_rolls_back_atomically() {
    let tmp = tempdir().unwrap();
    let dir = migrations_dir();
    let mut conn = Connection::open(tmp.path().join("db.sqlite")).unwrap();
    configure_connection(&conn, false).unwrap();
    apply_migrations(&mut conn, &dir).unwrap();
    let bad = tmp.path().join("migrations");
    fs::create_dir_all(&bad).unwrap();
    for entry in fs::read_dir(&dir).unwrap() {
        let p = entry.unwrap().path();
        fs::copy(&p, bad.join(p.file_name().unwrap())).unwrap();
    }
    fs::write(
        bad.join("005_bad.sql"),
        "CREATE TABLE partial_table(id INTEGER); INSERT INTO missing_table VALUES (1);",
    )
    .unwrap();
    let err = apply_migrations(&mut conn, &bad).unwrap_err();
    assert!(matches!(err, StorageError::InvalidMigration(_)));
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='partial_table'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(exists, 0);
    let ledger5: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM schema_migrations WHERE version=5",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(ledger5, 0);
}

#[test]
fn foreign_keys_and_asset_digest_uniqueness_are_enforced() {
    let store = SqliteStore::open_in_memory(&migrations_dir()).unwrap();
    let now = ts("2026-01-01T00:00:00Z");
    let missing_source = store.conn().execute(
        "INSERT INTO source_policies(id,source_id,version,policy_json,created_at)
         VALUES ('p','no-such-source','v1','{}',?1)",
        params![now.to_rfc3339()],
    );
    assert!(missing_source.is_err());

    let s = id::<SourceId>("source-1");
    store
        .insert_source(&s, "s", "folder", "reference", now)
        .unwrap();
    let row = |aid: &str, path: &str| di_storage::AssetRow {
        id: id::<AssetId>(aid),
        sha256: hash('a'),
        relative_path: path.into(),
        mime_type: "image/png".into(),
        size_bytes: 1,
        origin_kind: OriginKind::UserOwned,
        policy_snapshot_id: None,
        retention_until: None,
        policy_invalidated_at: None,
        rights_state: "active".into(),
        source_id: Some(s.clone()),
        created_at: now,
    };
    store.insert_asset(&row("asset-1", "a.png")).unwrap();
    assert!(store.insert_asset(&row("asset-2", "b.png")).is_err());
}

#[test]
fn single_writer_lock_backup_and_restore() {
    let tmp = tempdir().unwrap();
    let lock1 = SingleWriterLock::acquire(tmp.path()).unwrap();
    let metadata = fs::read_to_string(lock1.path()).unwrap();
    assert!(metadata.contains(&std::process::id().to_string()));
    assert!(matches!(
        SingleWriterLock::acquire(tmp.path()),
        Err(StorageError::Locked)
    ));
    drop(lock1);
    let _lock2 = SingleWriterLock::acquire(tmp.path()).unwrap();

    let db = tmp.path().join("work.sqlite");
    let store = SqliteStore::open(&db, &migrations_dir()).unwrap();
    let now = ts("2026-01-01T00:00:00Z");
    store
        .insert_project("project-1", "Backup Project", now)
        .unwrap();
    let dest = tmp.path().join("backup.sqlite");
    backup_database(&store.conn(), &dest).unwrap();
    let backup = Connection::open(&dest).unwrap();
    let name: String = backup
        .query_row("SELECT name FROM projects WHERE id='project-1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(name, "Backup Project");
    assert!(matches!(
        backup_database(&store.conn(), &dest),
        Err(StorageError::Io(_))
    ));
}

fn policy(
    pid: &str,
    sid: &SourceId,
    origin: OriginKind,
    status: PolicyStatus,
    permissions: OperationFlags,
    now: DateTime<Utc>,
) -> SourcePolicy {
    SourcePolicy {
        id: id::<PolicySnapshotId>(pid),
        source_id: sid.clone(),
        version: "v1".into(),
        origin,
        status,
        permissions,
        expires_at: Some(now + Duration::days(365)),
        revoked_at: None,
    }
}

fn asset_row(
    aid: &str,
    digest_char: char,
    origin: OriginKind,
    policy: Option<&SourcePolicy>,
    source: Option<&SourceId>,
    rights_state: &str,
    now: DateTime<Utc>,
) -> di_storage::AssetRow {
    di_storage::AssetRow {
        id: id::<AssetId>(aid),
        sha256: hash(digest_char),
        relative_path: format!("{aid}.png"),
        mime_type: "image/png".into(),
        size_bytes: 42,
        origin_kind: origin,
        policy_snapshot_id: policy.map(|p| p.id.clone()),
        retention_until: None,
        policy_invalidated_at: None,
        rights_state: rights_state.into(),
        source_id: source.cloned(),
        created_at: now,
    }
}

#[test]
fn rights_lineage_intersection_and_revocation_are_atomic() {
    let store = SqliteStore::open_in_memory(&migrations_dir()).unwrap();
    let now = ts("2026-01-01T00:00:00Z");
    let s1 = id::<SourceId>("source-1");
    let s2 = id::<SourceId>("source-2");
    store
        .insert_source(&s1, "Source One", "folder", "reference", now)
        .unwrap();
    store
        .insert_source(&s2, "Source Two", "folder", "reference", now)
        .unwrap();
    let p1 = policy(
        "policy-1",
        &s1,
        OriginKind::AuthorizedExternal,
        PolicyStatus::Active,
        flags(true, false, true),
        now,
    );
    let p_narrow = policy(
        "policy-narrow",
        &s1,
        OriginKind::AuthorizedExternal,
        PolicyStatus::Active,
        flags(true, false, false),
        now,
    );
    let p_broad = policy(
        "policy-broad",
        &s1,
        OriginKind::AuthorizedExternal,
        PolicyStatus::Active,
        flags(true, true, true),
        now,
    );
    let p2 = policy(
        "policy-2",
        &s2,
        OriginKind::UserOwned,
        PolicyStatus::Active,
        flags(true, true, true),
        now,
    );
    for p in [&p1, &p_narrow, &p_broad, &p2] {
        store.insert_policy(p).unwrap();
    }
    let root = asset_row(
        "asset-root",
        '1',
        OriginKind::AuthorizedExternal,
        Some(&p1),
        Some(&s1),
        "active",
        now,
    );
    let child = asset_row(
        "asset-child",
        '2',
        OriginKind::UserOwned,
        None,
        None,
        "active",
        now,
    );
    let narrow = asset_row(
        "asset-narrow",
        '3',
        OriginKind::AuthorizedExternal,
        Some(&p_narrow),
        Some(&s1),
        "active",
        now,
    );
    let broad = asset_row(
        "asset-broad",
        '4',
        OriginKind::AuthorizedExternal,
        Some(&p_broad),
        Some(&s1),
        "active",
        now,
    );
    let other = asset_row(
        "asset-other",
        '5',
        OriginKind::UserOwned,
        Some(&p2),
        Some(&s2),
        "active",
        now,
    );
    let unknown = asset_row(
        "asset-unknown",
        '6',
        OriginKind::Unknown,
        None,
        None,
        "active",
        now,
    );
    let missing = asset_row(
        "asset-missing",
        '7',
        OriginKind::UserOwned,
        None,
        None,
        "active",
        now,
    );
    for a in [&root, &child, &narrow, &broad, &other, &unknown, &missing] {
        store.insert_asset(a).unwrap();
    }

    // Lineage is multi-parent-capable and cycle/self rejected at the store boundary.
    store
        .add_lineage_edge(&root.id, &child.id, "derived_from", None, now)
        .unwrap();
    store
        .add_lineage_edge(
            &root.id,
            &narrow.id,
            "derived_from",
            Some(&p_narrow.id),
            now,
        )
        .unwrap();
    store
        .add_lineage_edge(&root.id, &broad.id, "derived_from", Some(&p_broad.id), now)
        .unwrap();
    assert!(matches!(
        store.add_lineage_edge(&child.id, &root.id, "derived_from", None, now),
        Err(StorageError::InvalidMigration(_))
    ));
    assert!(matches!(
        store.add_lineage_edge(&root.id, &root.id, "derived_from", None, now),
        Err(StorageError::InvalidMigration(_))
    ));
    assert_eq!(
        store.get_asset_parents(&child.id).unwrap(),
        vec![root.id.clone()]
    );

    for (grant_id, subject_type, subject_id, capability, action) in [
        (
            "grant-read",
            SubjectType::AgentHost,
            "agent-1",
            "asset.read",
            "*",
        ),
        (
            "grant-revoke",
            SubjectType::HumanUser,
            "user-1",
            "source.revoke",
            "*",
        ),
    ] {
        store
            .insert_grant(
                &Grant {
                    id: id::<GrantId>(grant_id),
                    subject_type,
                    subject_id: subject_id.into(),
                    capability: capability.into(),
                    resource_scope: "*".into(),
                    action: action.into(),
                    expires_at: Some(now + Duration::days(30)),
                    revoked_at: None,
                },
                "owner",
                now,
            )
            .unwrap();
    }

    // Seed dependent workflow task / job / evidence / derivative rows for revocation test.
    store.insert_project("project-1", "Project", now).unwrap();
    store
        .conn()
        .execute(
            "INSERT INTO workflow_runs(id,project_id,workflow_type,current_stage,status,context_version,checkpoint_json,created_at,updated_at)
             VALUES ('workflow-1','project-1','ingest','created','active',1,'{}',?1,?1)",
            params![now.to_rfc3339()],
        )
        .unwrap();
    store
        .insert_workflow_task_raw(
            &id("task-1"),
            &id("workflow-1"),
            di_domain::WorkflowTaskState::Ready,
            serde_json::json!({"source_id": "source-1"}),
            now,
        )
        .unwrap();
    store
        .insert_workflow_task_raw(
            &id("task-2"),
            &id("workflow-1"),
            di_domain::WorkflowTaskState::Ready,
            serde_json::json!({"source_id": "source-2"}),
            now,
        )
        .unwrap();
    store
        .insert_job_raw(
            "job-1",
            serde_json::json!({"source_id": "source-1"}),
            "queued",
            now,
        )
        .unwrap();
    store
        .insert_job_raw(
            "job-2",
            serde_json::json!({"source_id": "source-2"}),
            "queued",
            now,
        )
        .unwrap();
    store.insert_evidence("evidence-1", &child.id, now).unwrap();
    store
        .conn()
        .execute(
            "INSERT INTO asset_derivatives(id,source_asset_id,derivative_type,relative_path,created_at)
             VALUES ('deriv-1','asset-root','thumbnail','thumb.png',?1)",
            params![now.to_rfc3339()],
        )
        .unwrap();

    let app = Application::new(store, Box::new(FixedClock(now)));

    // Grant + policy + ancestry intersection.
    app.check_asset_access(
        SubjectType::AgentHost,
        "agent-1",
        &root.id,
        Operation::Display,
        None,
    )
    .unwrap();
    assert_eq!(
        app.check_asset_access(
            SubjectType::AgentHost,
            "agent-1",
            &root.id,
            Operation::Embed,
            None
        ),
        Err(AppError::PolicyBlocked(
            "POLICY_PERMISSION_NOT_GRANTED".into()
        ))
    );
    app.check_asset_access(
        SubjectType::AgentHost,
        "agent-1",
        &child.id,
        Operation::Display,
        None,
    )
    .unwrap();
    assert_eq!(
        app.check_asset_access(
            SubjectType::AgentHost,
            "agent-1",
            &child.id,
            Operation::Embed,
            None
        ),
        Err(AppError::PolicyBlocked(
            "POLICY_PERMISSION_NOT_GRANTED".into()
        ))
    );
    app.check_asset_access(
        SubjectType::AgentHost,
        "agent-1",
        &narrow.id,
        Operation::Display,
        None,
    )
    .unwrap();
    assert_eq!(
        app.check_asset_access(
            SubjectType::AgentHost,
            "agent-1",
            &broad.id,
            Operation::Display,
            None
        ),
        Err(AppError::PolicyBlocked("POLICY_BROADENS_PARENT".into()))
    );
    assert_eq!(
        app.check_asset_access(
            SubjectType::AgentHost,
            "agent-1",
            &unknown.id,
            Operation::Display,
            None
        ),
        Err(AppError::PolicyBlocked("POLICY_UNKNOWN_ORIGIN".into()))
    );
    assert_eq!(
        app.check_asset_access(
            SubjectType::AgentHost,
            "agent-1",
            &missing.id,
            Operation::Display,
            None
        ),
        Err(AppError::PolicyBlocked("POLICY_MISSING".into()))
    );
    assert_eq!(
        app.check_asset_access(
            SubjectType::AgentHost,
            "agent-2",
            &root.id,
            Operation::Display,
            None
        ),
        Err(AppError::PolicyBlocked("CAPABILITY_NOT_GRANTED".into()))
    );

    // Revocation without grant is denied and audited (redacted secret).
    let denied = app.revoke_source(
        SubjectType::AgentHost,
        "agent-1",
        &s1,
        Some("req-denied".into()),
    );
    assert_eq!(
        denied,
        Err(AppError::Forbidden("CAPABILITY_NOT_GRANTED".into()))
    );
    let denied_payload: String = app
        .store()
        .conn()
        .query_row(
            "SELECT payload_redacted_json FROM audit_events WHERE action='source.revoke' AND outcome='denied' ORDER BY created_at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(denied_payload.contains("[REDACTED]"));
    assert!(!denied_payload.contains("nwevo6xe"));

    // Inject an audit failure: revocation must roll back every mutation.
    app.store()
        .conn()
        .execute_batch(
            "CREATE TRIGGER fail_audit BEFORE INSERT ON audit_events
             WHEN NEW.resource_id = 'source-1'
             BEGIN SELECT RAISE(ABORT, 'audit store failure'); END;",
        )
        .unwrap();
    let failed = app.revoke_source(
        SubjectType::HumanUser,
        "user-1",
        &s1,
        Some("req-rollback".into()),
    );
    assert!(matches!(failed, Err(AppError::Storage(_))));
    {
        let guard = app.store().conn();
        let policy_status: String = guard
            .query_row(
                "SELECT policy_status FROM source_policies WHERE id='policy-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(policy_status, "active");
        let invalidated: Option<String> = guard
            .query_row(
                "SELECT policy_invalidated_at FROM assets WHERE id='asset-root'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(invalidated.is_none());
        let evidence_invalidated: Option<String> = guard
            .query_row(
                "SELECT policy_invalidated_at FROM evidence WHERE id='evidence-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(evidence_invalidated.is_none());
        let outbox: i64 = guard
            .query_row("SELECT COUNT(*) FROM outbox_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(outbox, 0);
        let task_state: String = guard
            .query_row(
                "SELECT state FROM workflow_tasks WHERE id='task-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(task_state, "ready");
        let job_state: String = guard
            .query_row("SELECT status FROM jobs WHERE id='job-1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(job_state, "queued");
    }
    app.store()
        .conn()
        .execute_batch("DROP TRIGGER fail_audit;")
        .unwrap();

    let outcome = app
        .revoke_source(SubjectType::HumanUser, "user-1", &s1, Some("req-ok".into()))
        .unwrap();
    assert_eq!(outcome.outbox_ids.len(), 3);
    assert_eq!(outcome.affected_assets, 4);
    let store = app.store();
    assert_eq!(
        store.get_policy(&p1.id).unwrap().unwrap().status,
        PolicyStatus::Revoked
    );
    for aid in ["asset-root", "asset-child", "asset-narrow", "asset-broad"] {
        let rec = store
            .get_asset_rights(&id::<AssetId>(aid))
            .unwrap()
            .unwrap();
        assert!(
            rec.policy_invalidated_at.is_some(),
            "{aid} should be invalidated"
        );
    }
    let evidence_invalidated: Option<String> = store
        .conn()
        .query_row(
            "SELECT policy_invalidated_at FROM evidence WHERE id='evidence-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(evidence_invalidated.is_some());
    let derivative_state: String = store
        .conn()
        .query_row(
            "SELECT rights_state FROM asset_derivatives WHERE id='deriv-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(derivative_state, "revoked");
    let other_rec = store.get_asset_rights(&other.id).unwrap().unwrap();
    assert!(other_rec.policy_invalidated_at.is_none());
    let task1: String = store
        .conn()
        .query_row(
            "SELECT state FROM workflow_tasks WHERE id='task-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let task2: String = store
        .conn()
        .query_row(
            "SELECT state FROM workflow_tasks WHERE id='task-2'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(task1, "blocked");
    assert_eq!(task2, "ready");
    let job1: String = store
        .conn()
        .query_row("SELECT status FROM jobs WHERE id='job-1'", [], |r| r.get(0))
        .unwrap();
    let job2: String = store
        .conn()
        .query_row("SELECT status FROM jobs WHERE id='job-2'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(job1, "blocked");
    assert_eq!(job2, "queued");
    let audit_payload: String = store
        .conn()
        .query_row(
            "SELECT payload_redacted_json FROM audit_events WHERE resource_id='source-1' AND outcome='succeeded'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(audit_payload.contains("[REDACTED]"));
    assert!(!audit_payload.contains("nwevo6xe"));
    let outbox_count: i64 = store
        .conn()
        .query_row("SELECT COUNT(*) FROM outbox_events", [], |r| r.get(0))
        .unwrap();
    assert_eq!(outbox_count, 3);
    let types: Vec<String> = {
        let guard = store.conn();
        let mut stmt = guard
            .prepare("SELECT event_type FROM outbox_events ORDER BY event_type")
            .unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.collect::<Result<Vec<_>, _>>().unwrap()
    };
    assert_eq!(
        types,
        vec![
            "asset.purge_requested",
            "derivative.invalidate_requested",
            "source.revoked"
        ]
    );
}

#[test]
fn fresh_migration_test() {
    let store = SqliteStore::open_in_memory(&migrations_dir()).unwrap();
    let conn = store.conn();
    for table in [
        "schema_migrations",
        "sources",
        "assets",
        "source_policies",
        "capability_grants",
        "audit_events",
        "outbox_events",
        "jobs",
        "workflow_runs",
        "workflow_tasks",
    ] {
        let found: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                params![table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "fresh migration missing table {table}");
    }
    let applied: i64 = conn
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
        .unwrap();
    assert!(applied >= 4, "expected 001..004 applied, got {applied}");
}
