//! Design IR schema fixtures, tree/cycle validation, hash determinism and version persistence.
use chrono::{TimeZone, Utc};
use di_design_ir::{
    build_screen_specs, canonical_json, content_hash, Action, Canvas, DesignIrDocument, Geometry,
    IrStore, IrValidator, Node, NodeKind, Page, Severity, Trigger, Viewport, SCHEMA_VERSION,
};
use rusqlite::Connection;
use std::path::PathBuf;

fn migration_files() -> Vec<PathBuf> {
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design-intelligence-workbench");
    let mut files: Vec<PathBuf> = ["reference/v4/database/migrations", "database/migrations"]
        .iter()
        .flat_map(|dir| std::fs::read_dir(root.join(dir)).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("sql"))
        .collect();
    files.sort();
    files
}

fn conn() -> Connection {
    let c = Connection::open_in_memory().unwrap();
    for path in migration_files() {
        c.execute_batch(&std::fs::read_to_string(&path).unwrap())
            .unwrap();
    }
    for project in ["prj-1", "project-demo-001"] {
        c.execute(
            "INSERT INTO projects(id, name, status, created_at, updated_at)
             VALUES (?1,'Demo','active','2026-12-21T00:00:00Z','2026-12-21T00:00:00Z')",
            [project],
        )
        .unwrap();
    }
    c
}

fn example_document() -> DesignIrDocument {
    let raw =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../../docs/design-intelligence-workbench/examples/design-ir-minimal.example.json",
        ))
        .unwrap();
    serde_json::from_str(&raw).unwrap()
}

fn text_node(id: &str) -> Node {
    Node {
        node_id: id.into(),
        kind: NodeKind::Text,
        name: id.into(),
        geometry: Geometry {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 20.0,
            rotation_deg: None,
            clip_content: None,
        },
        layout: None,
        style: None,
        text_content: Some("text".into()),
        asset_ref: None,
        component_ref: None,
        variant: None,
        accessibility: None,
        states: vec![],
        interactions: vec![],
        motion: None,
        provenance: None,
        children: vec![],
    }
}

fn document() -> DesignIrDocument {
    let mut doc = example_document();
    doc.version = 1;
    doc.pages[0].root.children.push(text_node("extra-text"));
    doc
}

fn codes(doc: &DesignIrDocument) -> Vec<&'static str> {
    IrValidator::validate(doc)
        .into_iter()
        .map(|i| i.code)
        .collect()
}

#[test]
fn example_fixture_is_schema_valid() {
    let doc = example_document();
    assert_eq!(doc.schema_version, SCHEMA_VERSION);
    assert_eq!(IrValidator::blockers(&doc), vec![]);
}

#[test]
fn negative_fixtures_are_rejected() {
    let mut bad_unit = document();
    bad_unit.unit = "px".into();
    assert!(codes(&bad_unit).contains(&"unit"));

    let mut bad_platform = document();
    bad_platform.platform_targets.clear();
    assert!(codes(&bad_platform).contains(&"platform_targets"));

    let mut bad_geometry = document();
    bad_geometry.pages[0].root.geometry.width = f64::NAN;
    assert!(codes(&bad_geometry).contains(&"geometry"));

    let mut bad_opacity = document();
    bad_opacity.pages[0].root.style = Some(di_design_ir::Style {
        fill: None,
        stroke: None,
        radius: None,
        shadow: None,
        opacity: Some(1.5),
        typography: None,
        effects: None,
    });
    assert!(codes(&bad_opacity).contains(&"style"));
}

#[test]
fn duplicate_node_and_page_ids_are_rejected() {
    let mut duplicate = document();
    let root_id = duplicate.pages[0].root.node_id.clone();
    duplicate.pages[0].root.children.push(text_node(&root_id));
    assert!(codes(&duplicate).contains(&"duplicate_id"));

    let mut page = document();
    let extra = page.pages[0].clone();
    page.pages.push(Page { ..extra });
    assert!(codes(&page).contains(&"duplicate_id"));
}

#[test]
fn token_alias_and_type_mismatches_are_rejected() {
    let mut doc = document();
    doc.tokens[0].alias_ref = Some("missing-token".into());
    assert!(codes(&doc).contains(&"alias_missing"));

    let mut cyclic = document();
    let mut a = cyclic.tokens[0].clone();
    a.token_id = "color-a".into();
    a.name = "color.a".into();
    a.alias_ref = Some("color-b".into());
    let mut b = cyclic.tokens[0].clone();
    b.token_id = "color-b".into();
    b.name = "color.b".into();
    b.alias_ref = Some("color-a".into());
    cyclic.tokens = vec![a, b];
    assert!(codes(&cyclic).contains(&"alias_cycle"));
}

#[test]
fn token_ref_type_must_match_the_style_slot() {
    let mut doc = document();
    doc.tokens[0].token_type = "spacing".into();
    doc.tokens[0].value = serde_json::json!(8);
    doc.pages[0].root.style = Some(di_design_ir::Style {
        fill: Some(serde_json::json!({"token_ref": "color-primary"})),
        stroke: None,
        radius: None,
        shadow: None,
        opacity: None,
        typography: None,
        effects: None,
    });
    let issues = IrValidator::validate(&doc);
    assert!(issues
        .iter()
        .any(|i| i.code == "token_type" && i.severity == Severity::Blocker));
}

#[test]
fn component_self_instantiation_is_a_cycle() {
    let mut doc = document();
    let mut root = doc.pages[0].root.clone();
    root.component_ref = Some("cmp-card".into());
    doc.components = vec![di_design_ir::Component {
        component_id: "cmp-card".into(),
        name: "Card".into(),
        category: "container".into(),
        root_node: root,
        variants: vec![],
        properties: vec![],
        slots: vec![],
        platforms: vec!["ios".into()],
        usage_rules: vec![],
        evidence_refs: vec![],
    }];
    assert!(codes(&doc).contains(&"component_cycle"));
}

#[test]
fn interaction_targets_must_resolve() {
    let mut doc = document();
    doc.pages[0].root.children[0].interactions = vec![di_design_ir::Interaction {
        interaction_id: "int-1".into(),
        trigger: Trigger::Tap,
        action: Action::Navigate,
        target_page_id: Some("page-missing".into()),
        target_node_id: None,
        target_state: None,
        platforms: None,
        motion_ref: None,
    }];
    assert!(codes(&doc).contains(&"interaction_target"));

    doc.pages[0].root.children[0].interactions[0].target_page_id =
        Some(doc.pages[0].page_id.clone());
    assert!(!codes(&doc).contains(&"interaction_target"));
}

#[test]
fn canonical_hash_is_key_order_independent() {
    let doc = document();
    let first = content_hash(&doc).unwrap();

    let value = serde_json::to_value(&doc).unwrap();
    let mut reordered = serde_json::Map::new();
    let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
    keys.reverse();
    for key in keys {
        reordered.insert(key.clone(), value[&key].clone());
    }
    let canonical_a = serde_json::to_string(&canonical_json(&value)).unwrap();
    let canonical_b =
        serde_json::to_string(&canonical_json(&serde_json::Value::Object(reordered))).unwrap();
    assert_eq!(canonical_a, canonical_b);
    assert_eq!(first, content_hash(&document()).unwrap());
    assert_eq!(first.len(), 64);

    let mut changed = document();
    changed.title = "Other".into();
    assert_ne!(first, content_hash(&changed).unwrap());
}

#[test]
fn persistence_versions_and_rejects_stale_or_identical_documents() {
    let c = conn();
    let store = IrStore::new(&c);
    let doc = document();
    let record = store.insert(&doc).unwrap();
    assert_eq!(record.version, 1);
    assert_eq!(
        store.latest("project-demo-001").unwrap().unwrap().version,
        1
    );

    let mut stale = doc.clone();
    stale.document_id = "doc-2".into();
    assert!(store.insert(&stale).is_err());

    let mut same_content = doc.clone();
    same_content.document_id = "doc-3".into();
    assert!(store.insert(&same_content).is_err());

    let mut next = doc.clone();
    next.document_id = "doc-4".into();
    next.version = 2;
    next.title = "Second".into();
    assert_eq!(store.insert(&next).unwrap().version, 2);
    assert_eq!(
        store
            .get("project-demo-001", 1)
            .unwrap()
            .unwrap()
            .document
            .title,
        doc.title
    );
    assert_eq!(
        store.latest("project-demo-001").unwrap().unwrap().version,
        2
    );
}

#[test]
fn persistence_keeps_penpot_as_a_reference_only() {
    let c = conn();
    let store = IrStore::new(&c);
    let record = store.insert(&document()).unwrap();
    store
        .record_baseline(
            "baseline-1",
            "project-demo-001",
            &record.id,
            None,
            Some(&"a".repeat(64)),
            "human-user",
            Utc.with_ymd_and_hms(2026, 12, 21, 0, 0, 0).unwrap(),
        )
        .unwrap();
    let columns: Vec<String> = c
        .prepare("SELECT name FROM pragma_table_info('design_ir_documents')")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|r| r.unwrap())
        .collect();
    assert!(columns.contains(&"content_hash".to_string()));
    assert!(!columns.contains(&"penpot_document".to_string()));
    let stored: String = c
        .query_row(
            "SELECT penpot_snapshot_hash FROM design_baselines WHERE id='baseline-1'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored.len(), 64);
}

#[test]
fn inferred_motion_without_confidence_is_blocked() {
    let mut doc = document();
    doc.pages[0].root.motion = Some(di_design_ir::Motion {
        motion_type: "fade".into(),
        duration_ms: None,
        delay_ms: None,
        easing: None,
        reduced_motion_behavior: None,
        evidence_status: di_design_ir::EvidenceStatus::Inferred,
        confidence: None,
    });
    assert!(codes(&doc).contains(&"motion_confidence"));
}

#[test]
fn canvas_and_viewport_declarations_are_required() {
    let mut doc = document();
    doc.canvas = Canvas {
        width: 390.0,
        height: 844.0,
        reference_viewport: Viewport {
            width: 390.0,
            height: 844.0,
            device_scale: None,
        },
        background: None,
    };
    assert!(!codes(&doc).contains(&"geometry"));
    doc.pages[0].viewport.width = 0.0;
    assert!(codes(&doc).contains(&"geometry"));
}
