//! P5-02: ChangeSet schema, IR diff, ownership protection and operation compiler fixtures.
use chrono::{TimeZone, Utc};
use di_design_ir::DesignIrDocument;
use di_penpot::changeset::{
    compile, ChangeSet, ChangeSetStatus, CompileRequest, Operation, Ownership, Risk,
};
use di_penpot::snapshot::{diff, Snapshot, SnapshotShape};
use serde_json::json;

fn example_ir() -> DesignIrDocument {
    let raw =
        std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../../docs/design-intelligence-workbench/examples/design-ir-minimal.example.json",
        ))
        .unwrap();
    serde_json::from_str(&raw).unwrap()
}

fn shape(node_ref: &str, node_id: Option<&str>, name: &str, x: f64) -> SnapshotShape {
    SnapshotShape {
        node_ref: node_ref.into(),
        name: name.into(),
        shape_type: "board".into(),
        x,
        y: 0.0,
        width: 100.0,
        height: 100.0,
        parent_ref: None,
        node_id: node_id.map(str::to_string),
        text: None,
        ..Default::default()
    }
}

fn request<'a>(
    base: &'a Snapshot,
    ir: &'a DesignIrDocument,
    ownership: &'a dyn Fn(&str) -> Ownership,
) -> CompileRequest<'a> {
    CompileRequest {
        id: "cs-1".into(),
        project_id: "project-demo-001".into(),
        penpot_link_id: "link-1".into(),
        session_ref: "penpot:sess-1@http://localhost:9001#file-1".into(),
        file_ref: "file-1".into(),
        created_at: Utc.with_ymd_and_hms(2026, 12, 21, 0, 0, 0).unwrap(),
        base,
        ir,
        ownership,
    }
}

fn all_engine(_: &str) -> Ownership {
    Ownership::Engine
}
fn all_human(_: &str) -> Ownership {
    Ownership::HumanManaged
}

#[test]
fn changeset_schema_tests() {
    let base = Snapshot::from_shapes("file-1", "Page 1", vec![]);
    let ir = example_ir();
    let out = compile(request(&base, &ir, &all_engine));
    let cs = out.change_set;
    assert_eq!(cs.status, ChangeSetStatus::Draft);
    assert_eq!(cs.content_hash.len(), 64);
    assert!(cs.impact_summary.contains("operation(s)"));
    assert!(cs.operations.iter().all(|o| !o.operation_id.is_empty()));
    assert!(cs.operations.iter().any(|o| o.op_type == "create_frame"));

    // Round-trips through JSON with the schema's `type` discriminator and risk enum.
    let json = serde_json::to_value(&cs).unwrap();
    assert!(json.get("content_hash").unwrap().is_string());
    let op0 = json["operations"][0].as_object().unwrap();
    assert!(op0.contains_key("type"));
    assert!(!op0.contains_key("op_type"));
    assert!(["low", "medium", "high"].contains(&op0["risk"].as_str().unwrap()));
    let back: ChangeSet = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, cs);

    // Unknown fields are refused (additionalProperties: false).
    let mut bad = json.clone();
    bad["operations"][0]["extra"] = json!(true);
    assert!(serde_json::from_value::<ChangeSet>(bad.clone()).is_err());
    let mut bad2 = json.clone();
    bad2["unexpected"] = json!(1);
    assert!(serde_json::from_value::<ChangeSet>(bad2).is_err());

    // Invalid status is refused.
    let mut bad3 = json;
    bad3["status"] = json!("done");
    assert!(serde_json::from_value::<ChangeSet>(bad3).is_err());

    // All schema status values round-trip.
    for status in [
        "draft",
        "validated",
        "awaiting_approval",
        "approved",
        "applying",
        "partially_applied",
        "applied",
        "verified",
        "rejected",
        "blocked",
        "failed",
        "needs_reconciliation",
        "cancelled",
    ] {
        let mut j = serde_json::to_value(&cs).unwrap();
        j["status"] = json!(status);
        let parsed: ChangeSet = serde_json::from_value(j).unwrap();
        assert_eq!(parsed.status.as_str(), status);
    }
}

#[test]
fn ir_diff_tests() {
    let ir = example_ir();

    // Empty base: nodes become create operations at low risk with base-snapshot precondition.
    let empty = Snapshot::from_shapes("file-1", "Page 1", vec![]);
    let created = compile(request(&empty, &ir, &all_engine));
    assert!(created
        .change_set
        .operations
        .iter()
        .any(|o| o.op_type == "create_frame"
            && o.risk == Risk::Low
            && o.precondition.as_ref().unwrap()["base_snapshot_hash"] == empty.snapshot_hash));
    assert!(created
        .change_set
        .operations
        .iter()
        .any(|o| o.op_type == "create_text"));

    // Base already matches the IR: no operations are produced.
    let mut shapes = Vec::new();
    fn collect(node: &di_design_ir::Node, out: &mut Vec<SnapshotShape>) {
        out.push(SnapshotShape {
            node_ref: format!("ref-{}", node.node_id),
            name: node.name.clone(),
            shape_type: "board".into(),
            x: node.geometry.x,
            y: node.geometry.y,
            width: node.geometry.width,
            height: node.geometry.height,
            parent_ref: None,
            node_id: Some(node.node_id.clone()),
            text: node.text_content.clone(),
            ..Default::default()
        });
        for c in &node.children {
            collect(c, out);
        }
    }
    for page in &ir.pages {
        collect(&page.root, &mut shapes);
    }
    let matching = Snapshot::from_shapes("file-1", "Page 1", shapes);
    let noop = compile(request(&matching, &ir, &all_engine));
    // Text fontWeight etc. is not compared, so the matching snapshot yields no ops and no deletes.
    assert!(
        noop.change_set.operations.is_empty(),
        "unexpected ops: {:?}",
        noop.change_set.operations
    );

    // Moving one geometry field produces exactly one update_node for that node.
    let mut moved_shapes = matching.shapes.clone();
    let idx = moved_shapes
        .iter()
        .position(|s| s.node_id.as_deref() == Some("title-dashboard"))
        .expect("title node");
    moved_shapes[idx].x = 64.0;
    let moved = Snapshot::from_shapes("file-1", "Page 1", moved_shapes);
    let diffed = compile(request(&moved, &ir, &all_engine));
    assert_eq!(diffed.change_set.operations.len(), 1);
    assert_eq!(diffed.change_set.operations[0].op_type, "update_node");
    let ir_x = ir.pages[0]
        .root
        .children
        .iter()
        .find(|n| n.node_id == "title-dashboard")
        .unwrap()
        .geometry
        .x;
    assert_eq!(
        diffed.change_set.operations[0].payload["patch"]["x"]
            .as_f64()
            .unwrap(),
        ir_x
    );

    // Unsupported IR features are reported, not silently dropped.
    let mut with_slot = example_ir();
    with_slot.pages[0].root.motion = Some(
        serde_json::from_value(json!({
            "motion_type": "fade",
            "duration_ms": 200,
            "easing": "ease-out",
            "evidence_status": "observed"
        }))
        .unwrap(),
    );
    let out = compile(request(&empty, &with_slot, &all_engine));
    assert!(out.unsupported.iter().any(|u| u.feature == "motion"));
}

#[test]
fn ownership_protection_tests() {
    let ir = example_ir();
    let mut base_shapes = vec![];
    fn collect(node: &di_design_ir::Node, out: &mut Vec<SnapshotShape>) {
        out.push(SnapshotShape {
            node_ref: format!("ref-{}", node.node_id),
            name: node.name.clone(),
            shape_type: "board".into(),
            x: node.geometry.x,
            y: node.geometry.y,
            width: node.geometry.width,
            height: node.geometry.height,
            parent_ref: None,
            node_id: Some(node.node_id.clone()),
            text: node.text_content.clone(),
            ..Default::default()
        });
        for c in &node.children {
            collect(c, out);
        }
    }
    for page in &ir.pages {
        collect(&page.root, &mut base_shapes);
    }
    // Human-managed nodes plus an unknown node with no plugin id.
    base_shapes.push(shape("ref-unknown", None, "Manual", 0.0));
    let base = Snapshot::from_shapes("file-1", "Page 1", base_shapes);

    // Human-owned node that the IR changed: reported unsupported, no update op.
    let mut moved_shapes = base.shapes.clone();
    let idx = moved_shapes
        .iter()
        .position(|s| s.node_id.as_deref() == Some("title-dashboard"))
        .unwrap();
    moved_shapes[idx].x = 99.0;
    let moved = Snapshot::from_shapes("file-1", "Page 1", moved_shapes);
    let out = compile(request(&moved, &ir, &all_human));
    assert!(!out
        .change_set
        .operations
        .iter()
        .any(|o| o.op_type == "update_node"));
    assert!(out
        .unsupported
        .iter()
        .any(|u| u.feature == "update" && u.node_id == "title-dashboard"));

    // Engine-owned node absent from the IR is withheld as a high-risk delete.
    let mut ir_missing = example_ir();
    ir_missing.pages[0]
        .root
        .children
        .retain(|n| n.node_id != "title-dashboard");
    let removed = compile(request(&base, &ir_missing, &all_engine));
    let del = removed
        .withheld
        .iter()
        .find(|o| o.op_type == "delete_node")
        .expect("withheld delete");
    assert_eq!(del.target_ref, "title-dashboard");
    assert_eq!(del.risk, Risk::High);
    assert!(del.precondition.is_some());
    assert!(!removed
        .change_set
        .operations
        .iter()
        .any(|o| o.op_type == "delete_node"));

    // Human-owned absent node is not deleted, even withheld.
    let removed_human = compile(request(&base, &ir_missing, &all_human));
    assert!(removed_human.withheld.is_empty());
    assert!(removed_human
        .unsupported
        .iter()
        .any(|u| u.feature == "delete" && u.node_id == "title-dashboard"));

    // Unknown node (no diw_node_id) is never touched.
    assert!(!removed
        .withheld
        .iter()
        .any(|o| o.target_ref == "ref-unknown"));
}

#[test]
fn operation_compiler_fixtures() {
    let op = |op_type: &str, payload: serde_json::Value| Operation {
        operation_id: format!("{op_type}.1"),
        op_type: op_type.into(),
        target_ref: "node-1".into(),
        payload,
        risk: Risk::Low,
        precondition: None,
        expected_result: None,
    };

    let page = op("create_page", json!({"name": "Page \"X\""}));
    let js = page.to_js();
    assert!(js.contains("penpot.createPage()"));
    assert!(js.contains(r#""Page \"X\"""#));

    let frame = op(
        "create_frame",
        json!({"name": "Frame", "x": 1, "y": 2, "width": 100, "height": 50}),
    );
    let js = frame.to_js();
    assert!(js.contains("penpot.createBoard()"));
    assert!(js.contains("b.resize(100, 50)"));
    assert!(js.contains("setPluginData('diw_node_id', \"node-1\")"));

    let rect = op(
        "create_shape",
        json!({"name": "Rect", "shape_type": "rect", "x": 0, "y": 0, "width": 10, "height": 10}),
    );
    assert!(rect.to_js().contains("penpot.createRectangle()"));
    let ellipse = op(
        "create_shape",
        json!({"name": "Dot", "shape_type": "ellipse", "x": 0, "y": 0, "width": 10, "height": 10}),
    );
    assert!(ellipse.to_js().contains("penpot.createEllipse()"));

    let text = op(
        "create_text",
        json!({"name": "T", "text": "Hello", "x": 0, "y": 0, "width": 50, "height": 20}),
    );
    let js = text.to_js();
    assert!(js.contains("penpot.createText(\"Hello\")"));

    let update = op(
        "update_node",
        json!({"patch": {"name": "Renamed", "x": 5.0, "y": 6.0, "width": 20.0, "height": 30.0}}),
    );
    let js = update.to_js();
    assert!(js.contains("s.name = \"Renamed\""));
    assert!(js.contains("s.x = 5"));
    assert!(js.contains("s.resize(20, 30)"));

    let delete = op("delete_node", json!({}));
    let js = delete.to_js();
    assert!(js.contains("s.remove()"));

    // Unverified operations compile to an explicit throw, never to executable raw code.
    for unsupported in [
        "create_image",
        "create_component",
        "create_component_instance",
        "set_design_token",
        "set_prototype_interaction",
    ] {
        let js = op(unsupported, json!({})).to_js();
        assert!(js.contains("throw new Error"));
        assert!(!js.contains("penpot.create"));
    }
    let unknown = op("raw_js", json!({})).to_js();
    assert!(unknown.contains("unknown operation raw_js"));

    // Untrusted names are JSON-encoded; quotes/backticks/newlines cannot escape the string literal.
    let evil = "x\";</script>\\`${process.exit(1)}"; // comment
    let js = op(
        "create_frame",
        json!({"name": evil, "x": 0, "y": 0, "width": 10, "height": 10}),
    )
    .to_js();
    assert!(js.contains(&serde_json::to_string(evil).unwrap()));
    assert!(!js.contains("process.exit(1))`"));
}

#[test]
fn visual_style_changes_hash_and_diff() {
    let mut base = shape("ref-1", Some("n1"), "Frame", 0.0);
    base.fills = json!([{"fillColor": "#ffffff", "fillOpacity": 1.0}]);
    base.opacity = 1.0;
    let before = Snapshot::from_shapes("file-1", "Page 1", vec![base.clone()]);

    let mut recolored = base.clone();
    recolored.fills = json!([{"fillColor": "#000000", "fillOpacity": 0.4}]);
    let after = Snapshot::from_shapes("file-1", "Page 1", vec![recolored]);
    assert_ne!(before.snapshot_hash, after.snapshot_hash);
    assert_ne!(before.node_hash("ref-1"), after.node_hash("ref-1"));
    assert!(diff(&before, &after)
        .iter()
        .any(|change| change.field == "fills"));

    let mut faded = base.clone();
    faded.opacity = 0.5;
    let faded_snapshot = Snapshot::from_shapes("file-1", "Page 1", vec![faded]);
    assert_ne!(before.snapshot_hash, faded_snapshot.snapshot_hash);
    assert!(diff(&before, &faded_snapshot)
        .iter()
        .any(|change| change.field == "opacity"));
}
