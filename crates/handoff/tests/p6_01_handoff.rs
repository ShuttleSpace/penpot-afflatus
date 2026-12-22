//! P6-01: manifest content, export-time rights re-check, artifact integrity and version rules.
use chrono::{Duration, TimeZone, Utc};
use di_application::RightsPort;
use di_asset_store::{sha256_hex, AssetStore, StoreConfig};
use di_design_ir::{
    Action, DesignIrDocument, EvidenceStatus, Geometry, IrStore, Motion, Node, NodeKind, NodeState,
    Trigger, Viewport,
};
use di_domain::{
    AssetId, OperationFlags, OriginKind, PolicySnapshotId, PolicyStatus, Sha256Digest, SourceId,
    SourcePolicy,
};
use di_handoff::{
    read_bundle, write_bundle, ExportRequest, HandoffError, HandoffExporter, VersionPolicy,
};
use di_storage::{AssetRow, SqliteStore};
use rusqlite::Connection;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

const PROJECT: &str = "project-demo-001";
const ASSET: &str = "asset-logo-001";
const NAMESPACE: &str = "rights";
/// A 1x1 PNG, so the store's extension/sniff check passes for a real image.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

fn spec_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design-intelligence-workbench")
}

fn migrations_dir() -> PathBuf {
    spec_root().join("database/migrations")
}

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 21, 3, 0, 0).unwrap()
}

struct Fixture {
    store: SqliteStore,
    assets: AssetStore,
    db: PathBuf,
    _root: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let db = root.path().join("workbench.db");
    let store = SqliteStore::open(&db, &migrations_dir()).unwrap();
    store.insert_project(PROJECT, "Demo", now()).unwrap();
    let assets =
        AssetStore::open(root.path().join("objects"), StoreConfig::new(NAMESPACE)).unwrap();
    Fixture {
        store,
        assets,
        db,
        _root: root,
    }
}

impl Fixture {
    /// A second connection to the same database: the exporter holds this one while it asks the
    /// store for rights, so sharing the store's own guard would deadlock on its mutex.
    fn conn(&self) -> Connection {
        let conn = Connection::open(&self.db).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn
    }
}

fn policy(export: bool, attribution: bool) -> SourcePolicy {
    SourcePolicy {
        id: "policy-1".parse::<PolicySnapshotId>().unwrap(),
        source_id: "source-1".parse::<SourceId>().unwrap(),
        version: "v1".into(),
        origin: OriginKind::UserOwned,
        status: PolicyStatus::Active,
        permissions: OperationFlags {
            can_display: true,
            can_store_metadata: true,
            can_export: export,
            requires_attribution: attribution,
            ..Default::default()
        },
        expires_at: Some(now() + Duration::days(30)),
        revoked_at: None,
    }
}

/// Stores the PNG in the asset store and registers it with a policy that allows export.
fn seed_asset(fx: &Fixture, policy_row: &SourcePolicy) {
    let stored = fx.assets.put(NAMESPACE, "logo.png", PNG).unwrap();
    // source_policies.source_id is a foreign key, so the source exists first.
    fx.store
        .insert_source(
            &policy_row.source_id,
            "Demo source",
            "penpot",
            "read",
            now(),
        )
        .unwrap();
    fx.store.insert_policy(policy_row).unwrap();
    fx.store
        .insert_asset(&AssetRow {
            id: AssetId::parse(ASSET).unwrap(),
            sha256: Sha256Digest::parse(stored.digest.as_str()).unwrap(),
            relative_path: "logo.png".into(),
            mime_type: "image/png".into(),
            size_bytes: PNG.len() as u64,
            origin_kind: OriginKind::UserOwned,
            policy_snapshot_id: Some(policy_row.id.clone()),
            retention_until: None,
            policy_invalidated_at: None,
            rights_state: "approved".into(),
            source_id: None,
            created_at: now(),
        })
        .unwrap();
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
        text_content: Some(id.into()),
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

fn required_states() -> Vec<NodeState> {
    ["loading", "empty", "error", "permission"]
        .iter()
        .map(|state| NodeState {
            state: (*state).to_string(),
            style_overrides: None,
            visible: None,
        })
        .collect()
}

/// A document that exercises every handoff path: three platform pages, an image with an asset,
/// an inferred (not observed) interaction and a platform that lacks a required capability.
fn document() -> DesignIrDocument {
    let raw = std::fs::read_to_string(spec_root().join("examples/design-ir-minimal.example.json"))
        .unwrap();
    let mut doc: DesignIrDocument = serde_json::from_str(&raw).unwrap();
    doc.platform_targets = vec!["ios".into(), "android".into(), "web".into()];
    doc.version = 1;

    let base = doc.pages[0].clone();
    let mut pages = Vec::new();
    for platform in ["ios", "android", "web"] {
        let mut page = base.clone();
        page.page_id = format!("page-{platform}");
        page.name = format!("Dashboard {platform}");
        page.platform = platform.into();
        page.viewport = Viewport {
            width: doc.canvas.reference_viewport.width,
            height: doc.canvas.reference_viewport.height,
            device_scale: None,
        };
        page.root.node_id = format!("root-{platform}");
        page.root.states = required_states();
        for (index, child) in page.root.children.iter_mut().enumerate() {
            child.node_id = format!("{platform}-node-{index}");
        }

        let mut image = text_node(&format!("{platform}-image"));
        image.kind = NodeKind::Image;
        image.asset_ref = Some(ASSET.into());
        page.root.children.push(image);

        let mut action = text_node(&format!("{platform}-action"));
        action.interactions = vec![di_design_ir::Interaction {
            interaction_id: format!("{platform}-open"),
            trigger: Trigger::Tap,
            action: Action::OpenOverlay,
            target_page_id: None,
            target_node_id: None,
            target_state: Some("loading".into()),
            platforms: None,
            motion_ref: None,
        }];
        // Inferred, with the confidence the spec requires of an inferred interaction.
        action.motion = Some(Motion {
            motion_type: "sheet".into(),
            duration_ms: Some(240),
            delay_ms: None,
            easing: Some("ease_out".into()),
            reduced_motion_behavior: None,
            evidence_status: EvidenceStatus::Inferred,
            confidence: Some(0.6),
        });
        if platform == "web" {
            // No capability profile is declared for web, so haptics cannot be supported.
            action.accessibility = Some(di_design_ir::Accessibility {
                role: Some("button".into()),
                label: Some("Open".into()),
                hint: None,
                decorative: None,
            });
        }
        page.root.children.push(action);
        pages.push(page);
    }
    doc.pages = pages;
    doc
}

fn exporter<'a>(fx: &'a Fixture, root: &Path) -> HandoffExporter<'a> {
    HandoffExporter {
        bundle_root: root.to_path_buf(),
        asset_store: &fx.assets,
        asset_namespace: NAMESPACE.into(),
    }
}

fn freeze_baseline(fx: &Fixture) -> String {
    let doc = document();
    IrStore::new(&fx.store.conn()).insert(&doc).unwrap();
    let conn = fx.conn();
    conn.execute(
        "INSERT INTO design_baselines(id, project_id, design_ir_document_id, approved_by,
            approved_at, status, created_at)
         VALUES ('baseline-1', ?1, 'doc-demo-001', 'human-reviewer',
            '2026-12-21T03:00:00Z', 'active', '2026-12-21T03:00:00Z')",
        rusqlite::params![PROJECT],
    )
    .unwrap();
    "baseline-1".into()
}

fn request(version: VersionPolicy) -> ExportRequest {
    ExportRequest {
        project_id: PROJECT.into(),
        handoff_id: "handoff-demo".into(),
        baseline_id: "baseline-1".into(),
        version,
        created_by: "human-user".into(),
        now: now(),
    }
}

fn handoff_rows(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM handoffs", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn manifest_schema_tests() {
    let fx = fixture();
    seed_asset(&fx, &policy(true, true));
    freeze_baseline(&fx);
    let out_root = tempfile::tempdir().unwrap();
    let conn = fx.conn();
    let outcome = exporter(&fx, out_root.path())
        .export(&conn, &fx.store, &request(VersionPolicy::Next))
        .unwrap();
    let manifest = &outcome.manifest;

    // The manifest names version, hash, platforms, components, tokens, assets, evidence, limits.
    assert_eq!(manifest.manifest_version, "1.0.0");
    assert_eq!(manifest.project_id, PROJECT);
    assert_eq!(manifest.version, 1);
    assert_eq!(manifest.design_baseline_id, "baseline-1");
    assert_eq!(manifest.design_ir_hash.len(), 64);
    assert!(manifest
        .design_ir_hash
        .chars()
        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    assert_eq!(manifest.platforms, vec!["ios", "android", "web"]);

    let roles: Vec<&str> = manifest.artifacts.iter().map(|a| a.role.as_str()).collect();
    for role in [
        "design_ir",
        "screen_spec",
        "tokens",
        "component_catalog",
        "evidence_index",
        "asset",
    ] {
        assert!(roles.contains(&role), "missing role {role} in {roles:?}");
    }
    for artifact in &manifest.artifacts {
        assert_eq!(artifact.sha256.len(), 64);
        assert!(artifact.bytes > 0, "{} is empty", artifact.artifact_id);
        assert!(!artifact.path.starts_with('/'));
        assert!(!artifact.path.contains(".."));
    }
    // The asset is attributed because its policy requires it.
    let asset = manifest
        .artifacts
        .iter()
        .find(|a| a.role == "asset")
        .unwrap();
    assert_eq!(
        asset.rights_attribution.as_deref(),
        Some(&["source-1 (user_owned)".to_string()][..])
    );

    // Unsupported prototype/interaction support is stated, never implied.
    assert!(!manifest.validation.limitations.is_empty());
    assert!(manifest
        .validation
        .limitations
        .iter()
        .any(|l| l.contains("prototype is not reproduced")));
    assert!(manifest
        .validation
        .limitations
        .iter()
        .any(|l| l.contains("does not declare capability haptics")));
    let support = manifest
        .contracts
        .iter()
        .find(|c| c["kind"] == "platform_support")
        .expect("platform_support contract");
    assert!(support["unsupported"]
        .as_array()
        .unwrap()
        .iter()
        .any(|u| u["capability"] == "haptics" && u["platform"] == "web"));

    // Serialized form matches the published schema's required set and rejects unknown fields.
    let value = serde_json::to_value(manifest).unwrap();
    let mut keys: Vec<&String> = value.as_object().unwrap().keys().collect();
    keys.sort();
    let mut expected = vec![
        "artifacts",
        "contracts",
        "created_at",
        "design_baseline_id",
        "design_ir_hash",
        "handoff_id",
        "manifest_version",
        "penpot_refs",
        "platforms",
        "project_id",
        "validation",
        "version",
    ];
    expected.sort();
    assert_eq!(keys, expected);
    assert!(value["validation"]["status"].is_string());
    assert!(value["created_at"].as_str().unwrap().ends_with('Z'));

    let mut extra = value.clone();
    extra["unexpected"] = serde_json::json!(true);
    assert!(serde_json::from_value::<di_handoff::HandoffManifest>(extra).is_err());

    // The schema itself accepts the exported manifest (validated by the repo's tooling).
    if let Ok(path) = std::env::var("DI_HANDOFF_MANIFEST_OUT") {
        std::fs::write(&path, serde_json::to_string_pretty(&value).unwrap()).unwrap();
    }
}

#[test]
fn rights_export_tests() {
    // A policy without export denies the whole export and leaves nothing behind.
    let fx = fixture();
    seed_asset(&fx, &policy(false, false));
    freeze_baseline(&fx);
    let out_root = tempfile::tempdir().unwrap();
    let conn = fx.conn();
    let err = exporter(&fx, out_root.path())
        .export(&conn, &fx.store, &request(VersionPolicy::Next))
        .unwrap_err();
    match err {
        HandoffError::RightsDenied(items) => {
            assert!(
                items
                    .iter()
                    .any(|i| i.contains("POLICY_PERMISSION_NOT_GRANTED")),
                "{items:?}"
            );
        }
        other => panic!("expected RightsDenied, got {other:?}"),
    }
    assert_eq!(handoff_rows(&conn), 0);
    assert!(!out_root.path().join("handoffs").exists());
    drop(conn);

    // A revoked policy is refused even though the asset row still exists.
    let fx = fixture();
    let mut revoked = policy(true, false);
    revoked.revoked_at = Some(now());
    revoked.status = PolicyStatus::Revoked;
    seed_asset(&fx, &revoked);
    freeze_baseline(&fx);
    let out_root = tempfile::tempdir().unwrap();
    let conn = fx.conn();
    let err = exporter(&fx, out_root.path())
        .export(&conn, &fx.store, &request(VersionPolicy::Next))
        .unwrap_err();
    assert!(format!("{err:?}").contains("POLICY_REVOKED"), "{err:?}");
    drop(conn);

    // An invalidated asset and an expired retention are refused before any bytes are written.
    for (invalidated, retention, expected) in [
        (Some(now()), None, "POLICY_INVALIDATED"),
        (None, Some(now() - Duration::days(1)), "RETENTION_EXPIRED"),
    ] {
        let fx = fixture();
        seed_asset(&fx, &policy(true, false));
        fx.store
            .conn()
            .execute(
                "UPDATE assets SET policy_invalidated_at = ?2, retention_until = ?3 WHERE id = ?1",
                rusqlite::params![
                    ASSET,
                    invalidated.map(|t| t.to_rfc3339()),
                    retention.map(|t| t.to_rfc3339()),
                ],
            )
            .unwrap();
        freeze_baseline(&fx);
        let out_root = tempfile::tempdir().unwrap();
        let conn = fx.conn();
        let err = exporter(&fx, out_root.path())
            .export(&conn, &fx.store, &request(VersionPolicy::Next))
            .unwrap_err();
        assert!(format!("{err:?}").contains(expected), "{expected}: {err:?}");
        assert_eq!(handoff_rows(&conn), 0);
    }

    // An asset the IR references but the store does not hold is refused.
    let fx = fixture();
    seed_asset(&fx, &policy(true, false));
    fx.store
        .conn()
        .execute(
            "UPDATE assets SET deleted_at = ?1",
            rusqlite::params![now().to_rfc3339()],
        )
        .unwrap();
    freeze_baseline(&fx);
    let out_root = tempfile::tempdir().unwrap();
    let conn = fx.conn();
    let err = exporter(&fx, out_root.path())
        .export(&conn, &fx.store, &request(VersionPolicy::Next))
        .unwrap_err();
    let caught = format!("{err:?}");
    assert!(
        caught.contains("ASSET_MISSING") || caught.contains("no rights record"),
        "{caught}"
    );
    drop(conn);

    // Only an active baseline of this project may be exported.
    let fx = fixture();
    seed_asset(&fx, &policy(true, false));
    freeze_baseline(&fx);
    fx.store
        .conn()
        .execute("UPDATE design_baselines SET status = 'superseded'", [])
        .unwrap();
    let out_root = tempfile::tempdir().unwrap();
    let conn = fx.conn();
    let err = exporter(&fx, out_root.path())
        .export(&conn, &fx.store, &request(VersionPolicy::Next))
        .unwrap_err();
    assert!(matches!(err, HandoffError::NotActiveBaseline(_)), "{err:?}");
}

#[test]
fn artifact_integrity_tests() {
    let fx = fixture();
    seed_asset(&fx, &policy(true, false));
    freeze_baseline(&fx);
    let out_root = tempfile::tempdir().unwrap();
    let conn = fx.conn();
    let outcome = exporter(&fx, out_root.path())
        .export(&conn, &fx.store, &request(VersionPolicy::Next))
        .unwrap();

    // The written bundle is exactly what the manifest declares.
    let bytes = std::fs::read(&outcome.bundle_path).unwrap();
    assert_eq!(sha256_hex(&bytes), outcome.bundle_sha256);
    let contents = read_bundle(&bytes).unwrap();
    assert_eq!(contents.manifest_json, outcome.manifest_json);
    assert_eq!(contents.files.len(), outcome.manifest.artifacts.len());

    // Content-addressed: the same inputs produce the same bundle bytes.
    let (again, again_hash) = write_bundle(&outcome.manifest_json, &contents.files).unwrap();
    assert_eq!(again, bytes);
    assert_eq!(again_hash, outcome.bundle_sha256);

    // A single flipped byte in an artifact is caught by the declared hash.
    let mut tampered = contents.files.clone();
    let target = tampered
        .iter_mut()
        .find(|(path, _)| path == "design/ir.json")
        .unwrap();
    target.1.push(b'\n');
    let (bad, _) = write_bundle(&outcome.manifest_json, &tampered).unwrap();
    let err = read_bundle(&bad).unwrap_err();
    let caught = format!("{err:?}");
    assert!(
        caught.contains("does not match manifest") || caught.contains("manifest says"),
        "{caught}"
    );

    // An undeclared member is refused rather than silently shipped.
    let mut extra = contents.files.clone();
    extra.push(("design/extra.json".into(), b"{}".to_vec()));
    let (with_extra, _) = write_bundle(&outcome.manifest_json, &extra).unwrap();
    let err = read_bundle(&with_extra).unwrap_err();
    assert!(format!("{err:?}").contains("members for"), "{err:?}");

    // A missing artifact is refused.
    let mut missing = contents.files.clone();
    missing.retain(|(path, _)| path != "design/tokens.json");
    let (without, _) = write_bundle(&outcome.manifest_json, &missing).unwrap();
    let err = read_bundle(&without).unwrap_err();
    assert!(
        format!("{err:?}").contains("is not in the bundle"),
        "{err:?}"
    );

    // Unsafe raw zip members are refused before manifest verification.
    let mut unsafe_member = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut unsafe_member);
        let opts = zip::write::SimpleFileOptions::default();
        writer.start_file("manifest.json", opts).unwrap();
        writer.write_all(outcome.manifest_json.as_bytes()).unwrap();
        for (path, data) in &contents.files {
            writer.start_file(path.as_str(), opts).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.start_file("../escape.json", opts).unwrap();
        writer.write_all(b"{}").unwrap();
        writer.finish().unwrap();
    }
    let err = read_bundle(&unsafe_member.into_inner()).unwrap_err();
    assert!(format!("{err:?}").contains("unsafe member path"), "{err:?}");

    // The manifest is canonical: re-serializing it does not change its hash.
    let value: serde_json::Value = serde_json::from_str(&outcome.manifest_json).unwrap();
    let canonical = di_design_ir::canonical_string(&value).unwrap();
    assert_eq!(sha256_hex(canonical.as_bytes()), outcome.manifest_hash);

    // A handoff id that would escape the bundle root is refused.
    let mut bad = request(VersionPolicy::Next);
    bad.handoff_id = "../escape".into();
    let err = exporter(&fx, out_root.path())
        .export(&conn, &fx.store, &bad)
        .unwrap_err();
    assert!(matches!(err, HandoffError::Invalid(_)), "{err:?}");
}

#[test]
fn bundle_roundtrip() {
    let fx = fixture();
    seed_asset(&fx, &policy(true, false));
    freeze_baseline(&fx);
    let out_root = tempfile::tempdir().unwrap();
    let conn = fx.conn();
    let exporter = exporter(&fx, out_root.path());

    let first = exporter
        .export(&conn, &fx.store, &request(VersionPolicy::Next))
        .unwrap();
    assert_eq!(first.version, 1);
    assert!(first.bundle_path.exists());

    // The stored row is the same manifest the bundle carries.
    let stored: String = conn
        .query_row(
            "SELECT manifest_json FROM handoffs WHERE project_id = ?1 AND version = 1",
            rusqlite::params![PROJECT],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored, first.manifest_json);

    // Re-exporting produces a new version and leaves the first untouched.
    let second = exporter
        .export(&conn, &fx.store, &request(VersionPolicy::Next))
        .unwrap();
    assert_eq!(second.version, 2);
    assert_ne!(second.manifest_hash, first.manifest_hash);
    assert_ne!(second.bundle_path, first.bundle_path);
    assert!(first.bundle_path.exists());
    let stored_first: String = conn
        .query_row(
            "SELECT manifest_json FROM handoffs WHERE project_id = ?1 AND version = 1",
            rusqlite::params![PROJECT],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored_first, first.manifest_json);

    // The same version's content cannot be rewritten, with identical or with different content.
    let err = exporter
        .export(&conn, &fx.store, &request(VersionPolicy::Exact(1)))
        .unwrap_err();
    assert!(matches!(err, HandoffError::Duplicate(_)), "{err:?}");
    conn.execute(
        "UPDATE handoffs SET manifest_json = '{\"tampered\":true}' WHERE project_id = ?1 AND version = 1",
        rusqlite::params![PROJECT],
    )
    .unwrap();
    let err = exporter
        .export(&conn, &fx.store, &request(VersionPolicy::Exact(1)))
        .unwrap_err();
    assert!(matches!(err, HandoffError::ImmutableVersion(_)), "{err:?}");
    assert_eq!(handoff_rows(&conn), 2);

    // Every bundle the export wrote reads back against its own manifest.
    for outcome in [&first, &second] {
        let bytes = std::fs::read(&outcome.bundle_path).unwrap();
        let contents = read_bundle(&bytes).unwrap();
        assert_eq!(contents.manifest.version, outcome.version);
        assert_eq!(contents.manifest.handoff_id, outcome.manifest.handoff_id);
        assert_eq!(
            contents.manifest.artifacts.len(),
            contents.files.len(),
            "v{} members",
            outcome.version
        );
    }

    // A baseline whose IR is gone cannot be exported.
    conn.execute("DELETE FROM handoffs", []).unwrap();
    conn.execute("DELETE FROM design_baselines", []).unwrap();
    conn.execute("DELETE FROM design_ir_documents", []).unwrap();
    let err = exporter
        .export(&conn, &fx.store, &request(VersionPolicy::Next))
        .unwrap_err();
    assert!(matches!(err, HandoffError::NotFound(_)), "{err:?}");
}

/// The rights port the exporter reads: the fixture store itself.
#[allow(dead_code)]
fn rights_of(fx: &Fixture) -> Option<di_application::AssetRightsRecord> {
    fx.store
        .get_asset_rights(&AssetId::parse(ASSET).unwrap())
        .unwrap()
}
