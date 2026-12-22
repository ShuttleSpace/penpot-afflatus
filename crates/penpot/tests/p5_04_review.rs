//! P5-04: review workflow, manual-edit conflicts and localized updates.
use chrono::{Duration, TimeZone, Utc};
use di_design_ir::DesignIrDocument;
use di_penpot::changeset::{self, ChangeSet, ChangeSetStatus, CompileRequest, Ownership, Risk};
use di_penpot::review::{
    acknowledge_conflicts, close_issue, create_issue, detect_conflicts, load_issue, localize,
    record_event, set_interpretation, ReviewError, ReviewIssue,
};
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
    conn
}

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 21, 2, 0, 0).unwrap()
}

fn issue() -> ReviewIssue {
    ReviewIssue {
        id: "issue-1".into(),
        project_id: "project-demo-001".into(),
        title: "Button spacing wrong".into(),
        original_feedback: "The primary button sits too close to the title.".into(),
        agent_interpretation: None,
        acceptance_criteria: vec!["button y >= 120".into()],
        status: "open".into(),
        penpot_page_ref: Some("DIW P5".into()),
        penpot_node_ref: Some("rect-p5-1".into()),
        created_at: now(),
        updated_at: now(),
    }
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
fn review_workflow_e2e() {
    let conn = db();
    create_issue(&conn, &issue()).unwrap();
    let loaded = load_issue(&conn, "issue-1").unwrap();
    assert_eq!(loaded.status, "open");
    assert_eq!(loaded.acceptance_criteria, vec!["button y >= 120"]);

    // Empty title and duplicate ids are rejected by schema/validation.
    let mut bad = issue();
    bad.id = "issue-2".into();
    bad.title = " ".into();
    assert!(matches!(
        create_issue(&conn, &bad).unwrap_err(),
        ReviewError::Validation(_)
    ));
    assert!(matches!(
        create_issue(&conn, &issue()).unwrap_err(),
        ReviewError::Storage(_)
    ));

    record_event(
        &conn,
        "issue-1",
        "comment",
        json!({"text": "checked"}),
        now() + Duration::seconds(1),
    )
    .unwrap();
    let interpreted = set_interpretation(
        &conn,
        "issue-1",
        "Move the button down by 24px",
        now() + Duration::seconds(2),
    )
    .unwrap();
    assert_eq!(
        interpreted.agent_interpretation.as_deref(),
        Some("Move the button down by 24px")
    );
    assert_eq!(interpreted.status, "in_review");
    assert!(matches!(
        set_interpretation(&conn, "issue-1", " ", now()).unwrap_err(),
        ReviewError::Validation(_)
    ));

    // Closing requires verified evidence; empty, unverified and unknown references are refused.
    assert!(matches!(
        close_issue(&conn, "issue-1", &[], now() + Duration::seconds(3)).unwrap_err(),
        ReviewError::EvidenceRequired(_)
    ));
    conn.execute(
        "INSERT INTO evidence(id, claim, source_type, source_ref, captured_at,
            verification_status, created_at)
         VALUES ('ev-pending','claim','penpot_readback','ref','2026-12-21T00:00:00Z','pending','2026-12-21T00:00:00Z')",
        [],
    )
    .unwrap();
    assert!(matches!(
        close_issue(
            &conn,
            "issue-1",
            &["ev-pending".into()],
            now() + Duration::seconds(3)
        )
        .unwrap_err(),
        ReviewError::EvidenceRequired(_)
    ));
    assert!(matches!(
        close_issue(
            &conn,
            "issue-1",
            &["missing-ref".into()],
            now() + Duration::seconds(3)
        )
        .unwrap_err(),
        ReviewError::EvidenceRequired(_)
    ));

    conn.execute(
        "INSERT INTO evidence(id, claim, source_type, source_ref, captured_at,
            verification_status, created_at)
         VALUES ('ev-verified','claim','penpot_readback','ref','2026-12-21T00:00:00Z','verified','2026-12-21T00:00:00Z')",
        [],
    )
    .unwrap();
    let closed = close_issue(
        &conn,
        "issue-1",
        &["ev-verified".into()],
        now() + Duration::seconds(4),
    )
    .unwrap();
    assert_eq!(closed.status, "closed");
    assert_eq!(load_issue(&conn, "issue-1").unwrap().status, "closed");

    // A verified change set is also acceptable evidence; the event trail is complete.
    conn.execute(
        "INSERT INTO penpot_links(id, project_id, file_url, file_ref, session_ref_redacted,
            connection_status, capabilities_json, created_at, updated_at)
         VALUES ('link-1','project-demo-001','http://localhost:9001','file-1','redacted',
            'connected','{}','2026-12-21T00:00:00Z','2026-12-21T00:00:00Z')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO change_sets(id, penpot_link_id, status, operations_json, impact_summary,
            created_at, base_snapshot_hash, content_hash)
         VALUES ('cs-verified','link-1','verified','[]','summary',
            '2026-12-21T00:00:00Z',?1,?2)",
        rusqlite::params!["0".repeat(64), "1".repeat(64)],
    )
    .unwrap();
    let mut issue2 = issue();
    issue2.id = "issue-2".into();
    issue2.created_at = now() + Duration::seconds(10);
    issue2.updated_at = issue2.created_at;
    create_issue(&conn, &issue2).unwrap();
    let closed2 = close_issue(
        &conn,
        "issue-2",
        &["cs-verified".into()],
        now() + Duration::seconds(11),
    )
    .unwrap();
    assert_eq!(closed2.status, "closed");

    let events: Vec<String> = conn
        .prepare(
            "SELECT event_type FROM review_events WHERE review_issue_id='issue-1' ORDER BY rowid",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert_eq!(events, vec!["created", "comment", "interpreted", "closed"]);

    // Unknown issue is NotFound.
    assert!(matches!(
        load_issue(&conn, "nope").unwrap_err(),
        ReviewError::NotFound(_)
    ));
}

#[test]
fn manual_edit_conflict_tests() {
    let anchored = Snapshot::from_shapes("file-1", "Page 1", vec![shape("n1", "a", "A", 0.0)]);
    let live_same = anchored.clone();
    let live_edited = Snapshot::from_shapes("file-1", "Page 1", vec![shape("n1", "a", "A", 42.0)]);
    let live_deleted = Snapshot::from_shapes("file-1", "Page 1", vec![]);

    let update = |precondition: Option<serde_json::Value>| changeset::Operation {
        operation_id: "update_node.a".into(),
        op_type: "update_node".into(),
        target_ref: "n1".into(),
        payload: json!({"patch": {"name": "B"}}),
        risk: Risk::Medium,
        precondition,
        expected_result: None,
    };

    // No divergence: no conflicts.
    let op = update(None);
    assert!(detect_conflicts(std::slice::from_ref(&op), &anchored, &live_same).is_empty());

    // Manual edit in Penpot: conflict requires a human, acknowledgement clears it.
    let mut conflicts = detect_conflicts(std::slice::from_ref(&op), &anchored, &live_edited);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].kind, "manual_edit");
    assert!(conflicts[0].requires_human);
    assert_eq!(conflicts[0].node_ref, "n1");
    assert_eq!(acknowledge_conflicts(&mut conflicts, &["n1".into()]), 0);
    assert!(!conflicts[0].requires_human);
    // Acknowledging a different node leaves the conflict open.
    let mut conflicts = detect_conflicts(std::slice::from_ref(&op), &anchored, &live_edited);
    assert_eq!(acknowledge_conflicts(&mut conflicts, &["other".into()]), 1);

    // Deleted remotely.
    let conflicts = detect_conflicts(std::slice::from_ref(&op), &anchored, &live_deleted);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].kind, "deleted_remotely");

    // Precondition mismatch while the node itself is unchanged since anchor.
    let mismatch = update(Some(json!({"expected_node_hash": "deadbeef"})));
    let conflicts = detect_conflicts(std::slice::from_ref(&mismatch), &anchored, &live_same);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].kind, "precondition_mismatch");

    // Non-update operations are not conflict-checked.
    let create = changeset::Operation {
        operation_id: "create_frame.b".into(),
        op_type: "create_frame".into(),
        target_ref: "n2".into(),
        payload: json!({}),
        risk: Risk::Low,
        precondition: None,
        expected_result: None,
    };
    assert!(detect_conflicts(&[create], &anchored, &live_deleted).is_empty());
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
fn localized_update_test() {
    let mut ir = example_ir();
    // Add a sibling so selecting the title reports a layout side effect.
    let mut subtitle = ir.pages[0].root.children[0].clone();
    subtitle.node_id = "subtitle-dashboard".into();
    subtitle.name = "Subtitle".into();
    subtitle.geometry.y = 80.0;
    ir.pages[0].root.children.push(subtitle);

    let base = Snapshot::from_shapes("file-1", "Page 1", vec![]);
    let engine = |_: &str| Ownership::Engine;
    let compiled = changeset::compile(CompileRequest {
        id: "cs-1".into(),
        project_id: "project-demo-001".into(),
        penpot_link_id: "link-1".into(),
        session_ref: "penpot:sess-1@http://localhost:9001#file-1".into(),
        file_ref: "file-1".into(),
        created_at: now(),
        base: &base,
        ir: &ir,
        ownership: &engine,
    });
    let mut cs = compiled.change_set;
    assert_eq!(cs.operations.len(), 3);
    cs.status = ChangeSetStatus::Approved;
    cs.approval = Some(di_penpot::changeset::Approval {
        approver: "human".into(),
        approved_at: now(),
        approved_content_hash: cs.content_hash.clone(),
    });

    let update = localize(&cs, &["title-dashboard".into()], &ir);
    assert_eq!(update.change_set.operations.len(), 1);
    assert_eq!(
        update.change_set.operations[0].target_ref,
        "title-dashboard"
    );
    assert_eq!(update.excluded.len(), 2);
    assert!(update.excluded.contains(&"root-dashboard".to_string()));
    assert!(update.excluded.contains(&"subtitle-dashboard".to_string()));
    assert_eq!(update.side_effects.len(), 1);
    assert_eq!(update.side_effects[0].node_id, "subtitle-dashboard");
    assert!(update.side_effects[0]
        .reason
        .contains("sibling of title-dashboard"));

    // The localized change set is a fresh draft: no approval, recomputed content hash.
    assert!(update.change_set.approval.is_none());
    assert_eq!(update.change_set.status, ChangeSetStatus::Draft);
    assert_ne!(update.change_set.content_hash, cs.content_hash);
    assert!(update.change_set.content_hash == update.change_set.compute_content_hash());
    let stored: ChangeSet =
        serde_json::from_str(&serde_json::to_string(&update.change_set).unwrap()).unwrap();
    assert_eq!(stored.operations.len(), 1);

    // Selecting a node with no siblings yields no side effects; selecting all keeps all.
    let root_only = localize(&cs, &["root-dashboard".into()], &ir);
    assert_eq!(root_only.change_set.operations.len(), 1);
    assert!(root_only.side_effects.is_empty());
    let all = localize(
        &cs,
        &[
            "root-dashboard".into(),
            "title-dashboard".into(),
            "subtitle-dashboard".into(),
        ],
        &ir,
    );
    assert_eq!(all.change_set.operations.len(), 3);
    assert!(all.excluded.is_empty());
    assert!(all.side_effects.is_empty());
}
