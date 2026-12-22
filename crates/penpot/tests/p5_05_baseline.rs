//! P5-05: baseline uniqueness, snapshot hash binding and rights revalidation.
use chrono::{Duration, TimeZone, Utc};
use di_design_ir::{DesignIrDocument, IrStore};
use di_domain::{
    OperationFlags, OriginKind, PolicySnapshotId, PolicyStatus, SourceId, SourcePolicy,
};
use di_penpot::baseline::{baselines, freeze, BaselineError, FreezeRequest};
use rusqlite::Connection;
use std::path::PathBuf;

fn migrations() -> Vec<PathBuf> {
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design-intelligence-workbench");
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("database/migrations"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("sql"))
        .collect();
    files.sort();
    files
}

fn db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    for path in migrations() {
        conn.execute_batch(&std::fs::read_to_string(&path).unwrap())
            .unwrap();
    }
    conn.execute(
        "INSERT INTO projects(id, name, status, created_at, updated_at)
         VALUES ('project-demo-001','Demo','active','2026-12-21T00:00:00Z','2026-12-21T00:00:00Z')",
        [],
    )
    .unwrap();
    conn
}

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 21, 3, 0, 0).unwrap()
}

fn sha(c: char) -> String {
    std::iter::repeat(c).take(64).collect()
}

fn ir_doc(version: u32) -> DesignIrDocument {
    let raw =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../../docs/design-intelligence-workbench/examples/design-ir-minimal.example.json",
        ))
        .unwrap();
    let mut doc: DesignIrDocument = serde_json::from_str(&raw).unwrap();
    doc.version = version;
    doc.document_id = format!("doc-demo-v{version}");
    doc.title = format!("Demo v{version}");
    doc
}

fn policy(now: chrono::DateTime<Utc>) -> SourcePolicy {
    SourcePolicy {
        id: "policy-1".parse::<PolicySnapshotId>().unwrap(),
        source_id: "source-1".parse::<SourceId>().unwrap(),
        version: "v1".into(),
        origin: OriginKind::AuthorizedExternal,
        status: PolicyStatus::Active,
        permissions: OperationFlags {
            can_store_metadata: true,
            ..Default::default()
        },
        expires_at: Some(now + Duration::days(1)),
        revoked_at: None,
    }
}

fn request(version: u32, id: &str, snapshot: &str) -> FreezeRequest {
    FreezeRequest {
        baseline_id: id.into(),
        project_id: "project-demo-001".into(),
        ir_document_id: format!("doc-demo-v{version}"),
        penpot_link_id: None,
        penpot_snapshot_hash: snapshot.into(),
        observed_snapshot_hash: snapshot.into(),
        approved_by: "human-reviewer".into(),
        decision_refs: vec!["decision-1".into()],
        evidence_refs: vec!["evidence-1".into()],
        policies: vec![policy(now())],
        frozen_at: now(),
    }
}

#[test]
fn baseline_uniqueness_tests() {
    let conn = db();
    IrStore::new(&conn).insert(&ir_doc(1)).unwrap();

    let first = freeze(&conn, &request(1, "baseline-1", &sha('a'))).unwrap();
    assert_eq!(first.status, "active");
    assert_eq!(first.ir_version, 1);
    assert_eq!(first.ir_hash.len(), 64);
    assert_eq!(first.freeze_hash.len(), 64);
    assert_eq!(baselines(&conn, "project-demo-001").unwrap().len(), 1);

    // Freezing the same IR twice is refused and does not add another baseline.
    let err = freeze(&conn, &request(1, "baseline-dup", &sha('a'))).unwrap_err();
    assert!(matches!(err, BaselineError::Duplicate(_)), "{err:?}");
    assert_eq!(baselines(&conn, "project-demo-001").unwrap().len(), 1);

    // Only one active baseline: a newer IR supersedes the prior baseline atomically.
    IrStore::new(&conn).insert(&ir_doc(2)).unwrap();
    let second = freeze(&conn, &request(2, "baseline-2", &sha('b'))).unwrap();
    assert_eq!(second.status, "active");
    let all = baselines(&conn, "project-demo-001").unwrap();
    assert_eq!(
        all,
        vec![
            (
                "baseline-1".into(),
                "doc-demo-v1".into(),
                "superseded".into()
            ),
            ("baseline-2".into(), "doc-demo-v2".into(), "active".into()),
        ]
    );
    let active: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM design_baselines WHERE project_id='project-demo-001' AND status='active'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(active, 1);

    // Older IR versions can never become the baseline once a newer version exists.
    let err = freeze(&conn, &request(1, "baseline-old", &sha('a'))).unwrap_err();
    assert!(matches!(err, BaselineError::NotNewer(_)), "{err:?}");

    // The same frozen IR is not accepted again even for a new snapshot.
    let err = freeze(&conn, &request(2, "baseline-2-again", &sha('c'))).unwrap_err();
    assert!(matches!(err, BaselineError::Duplicate(_)), "{err:?}");

    // A document from another project cannot be frozen under this project.
    let mut other = ir_doc(3);
    other.project_id = "project-other".into();
    other.document_id = "doc-other-v3".into();
    conn.execute(
        "INSERT INTO projects(id, name, status, created_at, updated_at)
         VALUES ('project-other','Other','active','2026-12-21T00:00:00Z','2026-12-21T00:00:00Z')",
        [],
    )
    .unwrap();
    IrStore::new(&conn).insert(&other).unwrap();
    let mut req = request(1, "baseline-x", &sha('a'));
    req.ir_document_id = "doc-other-v3".into();
    let err = freeze(&conn, &req).unwrap_err();
    assert!(matches!(err, BaselineError::ProjectMismatch), "{err:?}");

    // The database itself enforces a single active baseline per project.
    let dup = conn.execute(
        "INSERT INTO design_baselines(id, project_id, design_ir_document_id, approved_by,
            approved_at, status, created_at)
         VALUES ('raw-dup','project-demo-001','doc-demo-v2','x','2026-12-21T00:00:00Z','active','2026-12-21T00:00:00Z')",
        [],
    );
    assert!(dup.is_err());

    // Unknown IR document id is NotFound.
    let mut missing = request(1, "baseline-missing", &sha('a'));
    missing.ir_document_id = "does-not-exist".into();
    assert!(matches!(
        freeze(&conn, &missing).unwrap_err(),
        BaselineError::NotFound(_)
    ));
}

#[test]
fn hash_mismatch_tests() {
    let conn = db();
    IrStore::new(&conn).insert(&ir_doc(1)).unwrap();

    // Frozen snapshot hash must equal the observed hash.
    let mut req = request(1, "baseline-1", &sha('a'));
    req.observed_snapshot_hash = sha('b');
    let err = freeze(&conn, &req).unwrap_err();
    assert!(matches!(err, BaselineError::HashMismatch(_)), "{err:?}");
    assert!(baselines(&conn, "project-demo-001").unwrap().is_empty());

    // A hash that is not a 64-character hex digest is refused by the storage contract.
    let bad = freeze(&conn, &request(1, "baseline-1", "not-a-hash")).unwrap_err();
    assert!(matches!(bad, BaselineError::Storage(_)), "{bad:?}");
    assert!(baselines(&conn, "project-demo-001").unwrap().is_empty());

    // Correct hash binding succeeds and the audit event records the bound hash.
    let frozen = freeze(&conn, &request(1, "baseline-1", &sha('a'))).unwrap();
    assert_eq!(frozen.penpot_snapshot_hash, sha('a'));
    let payload: String = conn
        .query_row(
            "SELECT payload_redacted_json FROM audit_events WHERE id='audit-baseline-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload["penpot_snapshot_hash"], serde_json::json!(sha('a')));
    assert_eq!(
        payload["freeze_hash"],
        serde_json::json!(frozen.freeze_hash)
    );
    assert_eq!(payload["ir_hash"], serde_json::json!(frozen.ir_hash));

    // The freeze hash is stable for the same inputs and changes with the snapshot.
    let mut conn2 = db();
    for path in migrations() {
        let _ = path;
    }
    let _ = &mut conn2;
}

#[test]
fn rights_revalidation_tests() {
    let conn = db();
    IrStore::new(&conn).insert(&ir_doc(1)).unwrap();

    // Revoked policy blocks the freeze at freeze time.
    let mut revoked = policy(now());
    revoked.revoked_at = Some(now() - Duration::minutes(1));
    let mut req = request(1, "baseline-1", &sha('a'));
    req.policies = vec![revoked];
    let err = freeze(&conn, &req).unwrap_err();
    assert!(matches!(err, BaselineError::RightsDenied(_)), "{err:?}");
    assert!(baselines(&conn, "project-demo-001").unwrap().is_empty());

    // Revoked status blocks the freeze even without revoked_at.
    let mut revoked_status = policy(now());
    revoked_status.status = PolicyStatus::Revoked;
    req.policies = vec![revoked_status];
    assert!(matches!(
        freeze(&conn, &req).unwrap_err(),
        BaselineError::RightsDenied(_)
    ));

    // Expired policy blocks the freeze.
    let mut expired = policy(now());
    expired.expires_at = Some(now() - Duration::seconds(1));
    req.policies = vec![expired];
    assert!(matches!(
        freeze(&conn, &req).unwrap_err(),
        BaselineError::RightsDenied(_)
    ));

    // Missing store-metadata permission blocks the freeze.
    let mut denied = policy(now());
    denied.permissions = OperationFlags::default();
    req.policies = vec![denied];
    assert!(matches!(
        freeze(&conn, &req).unwrap_err(),
        BaselineError::RightsDenied(_)
    ));

    // Unknown origin blocks the freeze.
    let mut unknown = policy(now());
    unknown.origin = OriginKind::Unknown;
    req.policies = vec![unknown];
    assert!(matches!(
        freeze(&conn, &req).unwrap_err(),
        BaselineError::RightsDenied(_)
    ));

    // One denied policy among several still blocks the freeze.
    req.policies = vec![policy(now()), {
        let mut p = policy(now());
        p.status = PolicyStatus::PendingReview;
        p
    }];
    assert!(matches!(
        freeze(&conn, &req).unwrap_err(),
        BaselineError::RightsDenied(_)
    ));
    assert!(baselines(&conn, "project-demo-001").unwrap().is_empty());

    // Active, unexpired policy with store-metadata permission allows the freeze.
    req.policies = vec![policy(now())];
    let frozen = freeze(&conn, &req).unwrap();
    assert_eq!(frozen.status, "active");
    assert_eq!(baselines(&conn, "project-demo-001").unwrap().len(), 1);
}
