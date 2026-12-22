//! P5-03: approval binding, crash boundaries, partial apply recovery and live read-back.
use chrono::{TimeZone, Utc};
use di_design_ir::{DesignIrDocument, Geometry, Node, NodeKind};
use di_penpot::apply::{self, ApplyError, ApplyReport};
use di_penpot::bridge::{BridgeReply, RecordedBridge, ScriptBridge};
use di_penpot::changeset::{self, ChangeSet, ChangeSetStatus, CompileRequest, Ownership, Risk};
use di_penpot::inspect::{session_ref, Gateway};
use di_penpot::snapshot::{Snapshot, SnapshotShape};
use rusqlite::Connection;
use serde_json::json;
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
    conn.execute(
        "INSERT INTO penpot_links(id, project_id, file_url, file_ref, session_ref_redacted,
            connection_status, capabilities_json, created_at, updated_at)
         VALUES ('link-1','project-demo-001','http://localhost:9001','file-1',
            'penpot:sess-1@http://localhost:9001#file-1','connected','{}',
            '2026-12-21T00:00:00Z','2026-12-21T00:00:00Z')",
        [],
    )
    .unwrap();
    conn
}

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 21, 1, 0, 0).unwrap()
}

fn sess() -> di_penpot::session::SessionRef {
    session_ref(
        "sess-1",
        "http://localhost:9001",
        "file-1",
        "project-demo-001",
        "diw.penpot.session.sess-1",
    )
}

fn op(
    id: &str,
    op_type: &str,
    target: &str,
    payload: serde_json::Value,
    expected: serde_json::Value,
) -> changeset::Operation {
    changeset::Operation {
        operation_id: id.into(),
        op_type: op_type.into(),
        target_ref: target.into(),
        payload,
        risk: Risk::Low,
        precondition: Some(json!({"base_snapshot_hash": "00"})),
        expected_result: Some(expected),
    }
}

fn change_set(base: &Snapshot, ops: Vec<changeset::Operation>) -> ChangeSet {
    let mut cs = ChangeSet {
        id: "cs-1".into(),
        project_id: "project-demo-001".into(),
        penpot_link_id: "link-1".into(),
        session_ref: "penpot:sess-1@http://localhost:9001#file-1".into(),
        file_ref: "file-1".into(),
        base_snapshot_hash: base.snapshot_hash.clone(),
        content_hash: String::new(),
        operations: ops,
        impact_summary: "test change set".into(),
        status: ChangeSetStatus::Draft,
        approval: None,
        created_at: now(),
    };
    cs.content_hash = cs.compute_content_hash();
    cs
}

fn snapshot_reply(page: &str, shapes: &[SnapshotShape]) -> Result<BridgeReply, String> {
    let arr: Vec<serde_json::Value> = shapes
        .iter()
        .map(|s| {
            json!({
                "node_ref": s.node_ref, "name": s.name, "shape_type": s.shape_type,
                "x": s.x, "y": s.y, "width": s.width, "height": s.height,
                "parent_ref": s.parent_ref, "node_id": s.node_id, "text": s.text
            })
        })
        .collect();
    RecordedBridge::reply(json!({"page": page, "shapes": arr}))
}

fn shape(node_ref: &str, node_id: &str, name: &str, x: f64) -> SnapshotShape {
    SnapshotShape {
        node_ref: node_ref.into(),
        name: name.into(),
        shape_type: "board".into(),
        x,
        y: 0.0,
        width: 100.0,
        height: 100.0,
        parent_ref: None,
        node_id: Some(node_id.into()),
        text: None,
        ..Default::default()
    }
}

#[test]
fn matches_expected_fails_closed() {
    let snapshot = Snapshot::from_shapes("file-1", "Page 1", vec![shape("n1", "f1", "Frame", 0.0)]);
    let make = |expected: Option<serde_json::Value>| {
        let mut operation = op("op", "create_frame", "f1", json!({}), json!({}));
        operation.expected_result = expected;
        operation
    };
    assert!(!apply::matches_expected(&make(None), &snapshot));
    assert!(!apply::matches_expected(&make(Some(json!({}))), &snapshot));
    assert!(!apply::matches_expected(
        &make(Some(json!({"unknown": true}))),
        &snapshot
    ));
    assert!(!apply::matches_expected(
        &make(Some(json!({"name": "Wrong", "plugin_node_id": "f1"}))),
        &snapshot
    ));
    assert!(!apply::matches_expected(
        &make(Some(json!({"name": "Frame", "plugin_node_id": "other"}))),
        &snapshot
    ));
    assert!(!apply::matches_expected(
        &make(Some(json!({"absent": true}))),
        &snapshot
    ));
    assert!(apply::matches_expected(
        &make(Some(json!({"name": "Frame", "plugin_node_id": "f1"}))),
        &snapshot
    ));

    let mut update = make(Some(json!({"node_ref": "n1"})));
    update.op_type = "update_node".into();
    assert!(apply::matches_expected(&update, &snapshot));
    update.expected_result = Some(json!({"node_ref": "wrong"}));
    assert!(!apply::matches_expected(&update, &snapshot));

    let empty = Snapshot::from_shapes("file-1", "Page 1", vec![]);
    assert!(apply::matches_expected(
        &make(Some(json!({"absent": true}))),
        &empty
    ));
    assert!(!apply::matches_expected(
        &make(Some(json!({"absent": true, "name": "Frame"}))),
        &empty
    ));
}

#[test]
fn unknown_outcome_stops_before_next_operation_and_bad_readback_needs_reconciliation() {
    let conn = db();
    let base = Snapshot::from_shapes("file-1", "Page 1", vec![]);
    let frame_op = op(
        "create_frame.f1",
        "create_frame",
        "f1",
        json!({"name": "Frame", "x": 0, "y": 0, "width": 10, "height": 10}),
        json!({"name": "Frame", "plugin_node_id": "f1"}),
    );
    let rect_op = op(
        "create_shape.r1",
        "create_shape",
        "r1",
        json!({"name": "Rect", "shape_type": "rect", "x": 0, "y": 0, "width": 10, "height": 10}),
        json!({"name": "Rect", "plugin_node_id": "r1"}),
    );
    let cs = change_set(&base, vec![frame_op.clone(), rect_op.clone()]);
    apply::save(&conn, &cs).unwrap();
    apply::approve(&conn, "cs-1", "human", now()).unwrap();
    let gw = Gateway::connect(
        RecordedBridge::new(
            "2.18.7",
            vec![
                snapshot_reply("Page 1", &[]),
                Err("remote timeout after request was sent".into()),
                snapshot_reply("Page 1", &[]),
                snapshot_reply("Page 1", &[]),
            ],
        ),
        sess(),
    )
    .unwrap();
    let report = apply::apply(&conn, &gw, "cs-1", None).unwrap();
    assert_eq!(
        report.change_set.status,
        ChangeSetStatus::NeedsReconciliation
    );
    assert_eq!(report.outcomes.len(), 1);
    assert_eq!(report.outcomes[0].status, "unknown");
    let reconciliation: serde_json::Value = conn
        .query_row(
            "SELECT reconciliation_json FROM change_sets WHERE id='cs-1'",
            [],
            |r| r.get::<_, String>(0),
        )
        .map(|s| serde_json::from_str(&s).unwrap())
        .unwrap();
    assert_eq!(
        reconciliation["unknown_operations"],
        json!(["create_frame.f1"])
    );

    // A failing read-back still settles the change set into reconciliation instead of leaving
    // it stuck in `applying`.
    let conn2 = db();
    let cs2 = change_set(&base, vec![frame_op]);
    apply::save(&conn2, &cs2).unwrap();
    apply::approve(&conn2, "cs-1", "human", now()).unwrap();
    let gw2 = Gateway::connect(
        RecordedBridge::new(
            "2.18.7",
            vec![
                snapshot_reply("Page 1", &[]),
                Err("remote timeout".into()),
                Err("readback failed".into()),
                Err("after failed".into()),
            ],
        ),
        sess(),
    )
    .unwrap();
    let report2 = apply::apply(&conn2, &gw2, "cs-1", None).unwrap();
    assert_eq!(
        report2.change_set.status,
        ChangeSetStatus::NeedsReconciliation
    );
    assert_eq!(report2.outcomes.len(), 1);
    assert_eq!(report2.outcomes[0].status, "unknown");
    assert_eq!(
        apply::load(&conn2, "cs-1").unwrap().status,
        ChangeSetStatus::NeedsReconciliation
    );
}

#[test]
fn approval_hash_binding_tests() {
    let conn = db();
    let base = Snapshot::from_shapes("file-1", "Page 1", vec![]);
    let cs = change_set(
        &base,
        vec![op(
            "create_frame.f1",
            "create_frame",
            "f1",
            json!({"name": "Frame", "x": 0, "y": 0, "width": 10, "height": 10}),
            json!({"name": "Frame", "plugin_node_id": "f1"}),
        )],
    );
    apply::save(&conn, &cs).unwrap();

    // Unapproved change set cannot be applied.
    let bridge = RecordedBridge::new("2.18.7", vec![snapshot_reply("Page 1", &[])]);
    let gw = Gateway::connect(bridge, sess()).unwrap();
    let err = apply::apply(&conn, &gw, "cs-1", None).err().unwrap();
    assert!(matches!(err, ApplyError::NotApproved(_)));

    // Empty approver is refused; a real approval records the content hash.
    assert!(matches!(
        apply::approve(&conn, "cs-1", "  ", now()).unwrap_err(),
        ApplyError::NotApproved(_)
    ));
    let approved = apply::approve(&conn, "cs-1", "human-reviewer", now()).unwrap();
    assert_eq!(approved.status, ChangeSetStatus::Approved);
    assert_eq!(
        approved.approval.as_ref().unwrap().approved_content_hash,
        approved.content_hash
    );
    assert!(approved.approval_valid());

    // The approval is bound to the exact operations: any payload change invalidates it.
    let mut tampered = approved.clone();
    tampered.operations[0].payload["name"] = json!("Other");
    assert!(!tampered.approval_valid());
    assert_ne!(tampered.compute_content_hash(), approved.content_hash);

    // Changing the stored operations under the same approval hash is refused at apply time.
    conn.execute(
        "UPDATE change_sets SET operations_json=?1 WHERE id='cs-1'",
        rusqlite::params![serde_json::to_string(&tampered.operations).unwrap()],
    )
    .unwrap();
    let err = apply::apply(&conn, &gw, "cs-1", None).err().unwrap();
    assert!(matches!(err, ApplyError::ApprovalInvalid(_)));

    // A stored content hash that does not match the operations cannot be approved.
    apply::save(&conn, &cs).unwrap();
    conn.execute(
        "UPDATE change_sets SET content_hash=?1 WHERE id='cs-1'",
        rusqlite::params!["f".repeat(64)],
    )
    .unwrap();
    let err = apply::approve(&conn, "cs-1", "human", now()).unwrap_err();
    assert!(matches!(err, ApplyError::ApprovalInvalid(_)));

    // Changed base snapshot after approval is refused before applying anything.
    apply::save(&conn, &cs).unwrap();
    apply::approve(&conn, "cs-1", "human", now()).unwrap();
    let gw_changed = Gateway::connect(
        RecordedBridge::new(
            "2.18.7",
            vec![snapshot_reply("Page 1", &[shape("n1", "x", "A", 0.0)])],
        ),
        sess(),
    )
    .unwrap();
    let err = apply::apply(&conn, &gw_changed, "cs-1", None)
        .err()
        .unwrap();
    assert!(matches!(err, ApplyError::BaseChanged(_)));
}

#[test]
fn crash_boundary_tests() {
    let conn = db();
    let base = Snapshot::from_shapes("file-1", "Page 1", vec![]);
    let expected_shape = shape("n1", "f1", "Frame", 0.0);

    // Simulate a crash between the remote call and the log finish: row is left `unknown`.
    let mut cs = change_set(
        &base,
        vec![op(
            "create_frame.f1",
            "create_frame",
            "f1",
            json!({"name": "Frame", "x": 0, "y": 0, "width": 10, "height": 10}),
            json!({"name": "Frame", "plugin_node_id": "f1"}),
        )],
    );
    apply::save(&conn, &cs).unwrap();
    apply::approve(&conn, "cs-1", "human", now()).unwrap();
    cs.status = ChangeSetStatus::NeedsReconciliation;
    conn.execute(
        "UPDATE change_sets SET status='needs_reconciliation' WHERE id='cs-1'",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO penpot_operation_logs(id, change_set_id, operation_id, operation_index,
            target_ref, status, request_hash, outcome_state, started_at)
         VALUES ('log-1','cs-1','create_frame.f1',0,'f1','unknown','hash-1','unknown',?1)",
        rusqlite::params![now().to_rfc3339()],
    )
    .unwrap();

    // Reconcile reads back, matches the expected result and settles the operation as succeeded.
    let gw = Gateway::connect(
        RecordedBridge::new(
            "2.18.7",
            vec![snapshot_reply("Page 1", &[expected_shape.clone()])],
        ),
        sess(),
    )
    .unwrap();
    let resolved = apply::reconcile(&conn, &gw, "cs-1", None).unwrap();
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].status, "succeeded");
    assert_eq!(resolved[0].outcome_state, "known");
    let status: String = conn
        .query_row(
            "SELECT status FROM penpot_operation_logs WHERE id='log-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "succeeded");
    let cs_status: String = conn
        .query_row("SELECT status FROM change_sets WHERE id='cs-1'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(cs_status, "applied");

    // A crash whose read-back does not match leaves the operation unknown for a human.
    conn.execute(
        "UPDATE change_sets SET status='needs_reconciliation' WHERE id='cs-1'",
        [],
    )
    .unwrap();
    conn.execute(
        "UPDATE penpot_operation_logs SET status='unknown', outcome_state='unknown' WHERE id='log-1'",
        [],
    )
    .unwrap();
    let gw_mismatch = Gateway::connect(
        RecordedBridge::new("2.18.7", vec![snapshot_reply("Page 1", &[])]),
        sess(),
    )
    .unwrap();
    let resolved = apply::reconcile(&conn, &gw_mismatch, "cs-1", None).unwrap();
    assert_eq!(resolved[0].status, "failed");
    let state: String = conn
        .query_row(
            "SELECT outcome_state FROM penpot_operation_logs WHERE id='log-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(state, "known");

    // Remote calls are never made inside an open DB transaction.
    let conn2 = db();
    let cs2 = change_set(
        &base,
        vec![op(
            "create_frame.f1",
            "create_frame",
            "f1",
            json!({"name": "Frame", "x": 0, "y": 0, "width": 10, "height": 10}),
            json!({"name": "Frame", "plugin_node_id": "f1"}),
        )],
    );
    apply::save(&conn2, &cs2).unwrap();
    apply::approve(&conn2, "cs-1", "human", now()).unwrap();
    let gw2 = Gateway::connect(
        RecordedBridge::new("2.18.7", vec![snapshot_reply("Page 1", &[])]),
        sess(),
    )
    .unwrap();
    conn2.execute_batch("BEGIN").unwrap();
    let err = apply::apply(&conn2, &gw2, "cs-1", None).err().unwrap();
    assert!(matches!(err, ApplyError::TransactionOpen));
    conn2.execute_batch("ROLLBACK").unwrap();
}

#[test]
fn partial_apply_recovery() {
    let conn = db();
    let base = Snapshot::from_shapes("file-1", "Page 1", vec![]);
    let cs = change_set(
        &base,
        vec![
            op(
                "create_frame.f1",
                "create_frame",
                "f1",
                json!({"name": "Frame", "x": 0, "y": 0, "width": 10, "height": 10}),
                json!({"name": "Frame", "plugin_node_id": "f1"}),
            ),
            op(
                "create_shape.r1",
                "create_shape",
                "r1",
                json!({"name": "Rect", "shape_type": "rect", "x": 0, "y": 0, "width": 10, "height": 10}),
                json!({"name": "Rect", "plugin_node_id": "r1"}),
            ),
        ],
    );
    apply::save(&conn, &cs).unwrap();
    apply::approve(&conn, "cs-1", "human", now()).unwrap();

    let frame = shape("n1", "f1", "Frame", 0.0);
    let rect = shape("n2", "r1", "Rect", 0.0);
    let answers = vec![
        snapshot_reply("Page 1", &[]),                       // before
        RecordedBridge::reply(json!({"node_ref": "n1"})),    // op1 succeeds
        Err("remote timeout after request was sent".into()), // op2 outcome unknown
        snapshot_reply("Page 1", &[frame.clone()]),          // readback: op1 yes, op2 no
        snapshot_reply("Page 1", &[frame.clone()]),          // after
    ];
    let gw = Gateway::connect(RecordedBridge::new("2.18.7", answers), sess()).unwrap();
    let report: ApplyReport = apply::apply(&conn, &gw, "cs-1", None).unwrap();
    assert_eq!(
        report.change_set.status,
        ChangeSetStatus::NeedsReconciliation
    );
    assert!(!report.remote_call_in_transaction);
    assert_eq!(report.outcomes.len(), 2);
    assert_eq!(report.outcomes[0].status, "succeeded");
    assert_eq!(report.outcomes[1].outcome_state, "unknown");
    assert!(report.outcomes[1].status == "unknown");

    // The unknown row is not retried blindly; reconcile settles it from read-back.
    let gw_reconcile = Gateway::connect(
        RecordedBridge::new(
            "2.18.7",
            vec![snapshot_reply("Page 1", &[frame.clone(), rect.clone()])],
        ),
        sess(),
    )
    .unwrap();
    let resolved = apply::reconcile(&conn, &gw_reconcile, "cs-1", None).unwrap();
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].status, "succeeded");
    let cs = apply::load(&conn, "cs-1").unwrap();
    assert_eq!(cs.status, ChangeSetStatus::Applied);

    // Verification requires the expected results in the read-back; it moves to verified.
    let gw_verify = Gateway::connect(
        RecordedBridge::new(
            "2.18.7",
            vec![snapshot_reply("Page 1", &[frame.clone(), rect.clone()])],
        ),
        sess(),
    )
    .unwrap();
    let verified = apply::verify(&conn, &gw_verify, "cs-1", None).unwrap();
    assert_eq!(verified.change_set.status, ChangeSetStatus::Verified);

    // A missing expected result refuses verification.
    let conn3 = db();
    let cs3 = change_set(
        &base,
        vec![op(
            "create_frame.f1",
            "create_frame",
            "f1",
            json!({"name": "Frame", "x": 0, "y": 0, "width": 10, "height": 10}),
            json!({"name": "Frame", "plugin_node_id": "f1"}),
        )],
    );
    apply::save(&conn3, &cs3).unwrap();
    apply::approve(&conn3, "cs-1", "human", now()).unwrap();
    let gw_ok = Gateway::connect(
        RecordedBridge::new(
            "2.18.7",
            vec![
                snapshot_reply("Page 1", &[]),
                RecordedBridge::reply(json!({"node_ref": "n1"})),
                snapshot_reply("Page 1", &[frame.clone()]),
            ],
        ),
        sess(),
    )
    .unwrap();
    apply::apply(&conn3, &gw_ok, "cs-1", None).unwrap();
    let gw_missing = Gateway::connect(
        RecordedBridge::new("2.18.7", vec![snapshot_reply("Page 1", &[])]),
        sess(),
    )
    .unwrap();
    let err = apply::verify(&conn3, &gw_missing, "cs-1", None)
        .err()
        .unwrap();
    assert!(matches!(err, ApplyError::NeedsReconciliation(_)));
    assert_eq!(
        apply::load(&conn3, "cs-1").unwrap().status,
        ChangeSetStatus::NeedsReconciliation
    );
}

fn example_ir() -> DesignIrDocument {
    let raw =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../../docs/design-intelligence-workbench/examples/design-ir-minimal.example.json",
        ))
        .unwrap();
    serde_json::from_str(&raw).unwrap()
}

#[test]
fn real_read_back_visual_structural_tests() {
    if std::env::var("DIW_LIVE_PENPOT").as_deref() != Ok("1") {
        eprintln!("SKIP: DIW_LIVE_PENPOT=1 not set; live read-back not executed");
        return;
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let python = std::env::var("DIW_PYTHON")
        .unwrap_or_else(|_| root.join(".venv/bin/python").to_string_lossy().into_owned());
    let file = std::env::var("DIW_PENPOT_FILE_ID").unwrap_or_else(|_| {
        std::fs::read_to_string("/tmp/diw-penpot/phase5-file-id.txt")
            .unwrap()
            .trim()
            .to_string()
    });
    let bridge = ScriptBridge::new(
        vec![
            python,
            root.join("tests/penpot/live_bridge.py")
                .to_string_lossy()
                .into_owned(),
        ],
        file.clone(),
    );
    let gw = Gateway::connect(bridge, sess()).expect("connect live penpot");
    // Fresh base read-back: inspection only.
    let base = gw.inspect_page(Some("DIW P5")).expect("inspect base");
    let existing = base
        .by_node_id("rect-p5-1")
        .expect("P5 rect present")
        .node_ref
        .clone();
    let before_png = gw.bridge().export_shape(&existing).expect("export before");
    let before_hash = before_png["sha256"].as_str().unwrap().to_string();

    // Tiny IR with unique ids: one frame + one child rect.
    let pid = std::process::id();
    let mut ir = example_ir();
    let frame_id = format!("live-frame-{pid}");
    let rect_id = format!("live-rect-{pid}");
    {
        let page = &mut ir.pages[0];
        page.root.node_id = frame_id.clone();
        page.root.name = format!("Live Frame {pid}");
        page.root.geometry = Geometry {
            x: 0.0,
            y: 0.0,
            width: 120.0,
            height: 80.0,
            rotation_deg: None,
            clip_content: None,
        };
        let mut rect: Node = page.root.children[0].clone();
        rect.node_id = rect_id.clone();
        rect.kind = NodeKind::Rectangle;
        rect.name = format!("Live Rect {pid}");
        rect.geometry = Geometry {
            x: 10.0,
            y: 10.0,
            width: 40.0,
            height: 20.0,
            rotation_deg: None,
            clip_content: None,
        };
        rect.text_content = None;
        rect.children.clear();
        page.root.children = vec![rect];
    }

    let engine = |_: &str| Ownership::Engine;
    let compiled = changeset::compile(CompileRequest {
        id: format!("cs-live-{pid}"),
        project_id: "project-demo-001".into(),
        penpot_link_id: "link-1".into(),
        session_ref: "penpot:sess-1@http://localhost:9001#file-1".into(),
        file_ref: file.clone(),
        created_at: Utc::now(),
        base: &base,
        ir: &ir,
        ownership: &engine,
    });
    assert_eq!(compiled.change_set.operations.len(), 2);
    assert!(compiled
        .change_set
        .operations
        .iter()
        .all(|o| o.op_type.starts_with("create_")));
    assert!(
        compiled.unsupported.is_empty(),
        "{:?}",
        compiled.unsupported
    );

    if let Ok(conn) = Connection::open(format!("/tmp/diw-penpot/p5-live-{pid}.sqlite")) {
        for path in migrations() {
            conn.execute_batch(&std::fs::read_to_string(&path).unwrap())
                .unwrap();
        }
        conn.execute(
            "INSERT OR IGNORE INTO projects(id, name, status, created_at, updated_at)
             VALUES ('project-demo-001','Demo','active','2026-12-21T00:00:00Z','2026-12-21T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO penpot_links(id, project_id, file_url, file_ref,
                session_ref_redacted, connection_status, capabilities_json, created_at, updated_at)
             VALUES ('link-1','project-demo-001','http://localhost:9001',?1,
                'penpot:sess-1@http://localhost:9001#file-1','connected','{}',
                '2026-12-21T00:00:00Z','2026-12-21T00:00:00Z')",
            rusqlite::params![file],
        )
        .unwrap();

        let mut cs = compiled.change_set;
        cs.id = format!("cs-live-{pid}");
        apply::save(&conn, &cs).unwrap();
        apply::approve(&conn, &cs.id, "live-probe", Utc::now()).unwrap();

        let report = apply::apply(&conn, &gw, &cs.id, Some("DIW P5")).expect("live apply");
        assert_eq!(report.change_set.status, ChangeSetStatus::Applied);
        assert!(!report.remote_call_in_transaction);

        // Structural read-back: both nodes are present with the requested geometry.
        let after = &report.snapshot_after;
        let frame = after.by_node_id(&frame_id).expect("frame readback");
        assert_eq!(frame.name, format!("Live Frame {pid}"));
        assert!((frame.width - 120.0).abs() < 0.01);
        let rect = after.by_node_id(&rect_id).expect("rect readback");
        assert_eq!(rect.name, format!("Live Rect {pid}"));

        // Verify transitions to verified from the same read-back contract.
        let verified = apply::verify(&conn, &gw, &cs.id, Some("DIW P5")).expect("verify");
        assert_eq!(verified.change_set.status, ChangeSetStatus::Verified);

        // Visual read-back: the created frame renders, and a second export is byte-identical.
        let new_png = gw
            .bridge()
            .export_shape(&frame.node_ref)
            .expect("export new frame");
        let new_hash = new_png["sha256"].as_str().unwrap().to_string();
        let new_png2 = gw
            .bridge()
            .export_shape(&frame.node_ref)
            .expect("export new frame again");
        assert_eq!(new_hash, new_png2["sha256"].as_str().unwrap());
        // An unrelated existing shape renders unchanged.
        let after_png = gw.bridge().export_shape(&existing).expect("export after");
        assert_eq!(before_hash, after_png["sha256"].as_str().unwrap());
        println!(
            "live apply ok: frame={} rect={} new_frame_png={} unrelated_png_unchanged=true",
            frame_id, rect_id, new_hash
        );
    }
}
