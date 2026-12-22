//! Phase 7 P7-01 end-to-end acceptance over the real Application/Storage/Bundle stack.
//!
//! Every step goes through the same library facades the CLI, API and workbench adapters use;
//! no test seeds workflow state with raw SQL writes.
use chrono::{Duration, Utc};
use di_application::phase2::{ImportFileInput, ImportStatus};
use di_application::phase3::ObservationService;
use di_application::phase4::{DirectionService, TokenService};
use di_application::{AppError, Application, FixedClock, RightsPort};
use di_asset_store::{AssetStore, StoreConfig};
use di_design_ir::{DesignIrDocument, IrStore, NodeKind};
use di_domain::phase4::{
    DesignToken, TokenSet, TokenStatus, TokenType, TokenValue,
};
use di_domain::{
    AssetId, BoundingBox, CoordinateSpace, EntityKind, Grant, GrantId, ImageSize, Operation,
    OperationFlags, OriginKind, PolicySnapshotId, PolicyStatus, ProjectId, Sha256Digest,
    SourceId, SourcePolicy, SubjectType,
};
use di_handoff::{read_bundle, ExportRequest, HandoffExporter, VersionPolicy};
use di_intelligence::{DirectionDecision, Inference};
use di_retrieval::{detail, rebuild_index, upsert_document, LibraryQuery, LibraryRecord};
use di_storage::{AssetRow, SqliteStore};
use di_workbench::phase2::Workspace;
use rusqlite::Connection;
use std::path::PathBuf;

const NAMESPACE: &str = "rights";
const ASSET_ID: &str = "asset-e2e-001";
const SOURCE_ID: &str = "source-e2e-001";
const POLICY_ID: &str = "policy-e2e-001";
const REVIEWER: &str = "reviewer-e2e";
const FIXTURE: &str = "ui-sample-01.png";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn spec_root() -> PathBuf {
    repo_root().join("docs/design-intelligence-workbench")
}

fn migrations_dir() -> PathBuf {
    spec_root().join("database/migrations")
}

fn fixture_bytes() -> Vec<u8> {
    let path = repo_root().join("tests/fixtures/vision/images").join(FIXTURE);
    std::fs::read(&path).expect("vision fixture PNG exists")
}

fn fixture_digest() -> String {
    di_asset_store::sha256_hex(&fixture_bytes())
}

fn owned_policy(now: chrono::DateTime<Utc>, index_text: bool) -> SourcePolicy {
    SourcePolicy {
        id: POLICY_ID.parse::<PolicySnapshotId>().unwrap(),
        source_id: SOURCE_ID.parse::<SourceId>().unwrap(),
        version: "v1".into(),
        origin: OriginKind::UserOwned,
        status: PolicyStatus::Active,
        permissions: OperationFlags {
            can_display: true,
            can_analyze_transiently: true,
            can_store_metadata: true,
            can_persist_binary: true,
            can_index_text: index_text,
            can_store_derived_summary: true,
            can_export: true,
            ..Default::default()
        },
        expires_at: Some(now + Duration::days(30)),
        revoked_at: None,
    }
}

fn fixture_import_input(bytes: &[u8]) -> ImportFileInput {
    // The fixture's declared authorization: display/metadata/persist/derived/export yes,
    // cache/index_text/embed no.
    ImportFileInput {
        path: format!("imports/{FIXTURE}"),
        sha256: Sha256Digest::parse(&di_asset_store::sha256_hex(bytes)).unwrap(),
        size_bytes: bytes.len() as u64,
        rights: OriginKind::UserOwned,
        permissions: OperationFlags {
            can_display: true,
            can_analyze_transiently: true,
            can_store_metadata: true,
            can_persist_binary: true,
            can_store_derived_summary: true,
            can_export: true,
            ..Default::default()
        },
        evidence: "fixture-authorization-2026-12-20 (project-local synthetic; no third-party/user data)"
            .into(),
    }
}

fn register_asset(
    ws: &Workspace,
    assets: &AssetStore,
    now: chrono::DateTime<Utc>,
    bytes: &[u8],
) -> AssetRow {
    let policy = owned_policy(now, false);
    ws.store().insert_source(&policy.source_id, "E2E synthetic source", "local", "read", now).unwrap();
    ws.store().insert_policy(&policy).unwrap();
    let stored = assets.put(NAMESPACE, FIXTURE, bytes).unwrap();
    let row = AssetRow {
        id: AssetId::parse(ASSET_ID).unwrap(),
        sha256: Sha256Digest::parse(stored.digest.as_str()).unwrap(),
        relative_path: FIXTURE.into(),
        mime_type: "image/png".into(),
        size_bytes: bytes.len() as u64,
        origin_kind: OriginKind::UserOwned,
        policy_snapshot_id: Some(policy.id.clone()),
        retention_until: None,
        policy_invalidated_at: None,
        rights_state: "approved".into(),
        source_id: Some(policy.source_id.clone()),
        created_at: now,
    };
    ws.store().insert_asset(&row).unwrap();
    row
}

fn required_states() -> Vec<di_design_ir::NodeState> {
    ["loading", "empty", "error", "permission"]
        .iter()
        .map(|state| di_design_ir::NodeState {
            state: (*state).to_string(),
            style_overrides: None,
            visible: None,
        })
        .collect()
}

fn ir_document(project_id: &str, asset_id: &str, now: chrono::DateTime<Utc>) -> DesignIrDocument {
    let raw = std::fs::read_to_string(spec_root().join("examples/design-ir-minimal.example.json"))
        .unwrap();
    let mut doc: DesignIrDocument = serde_json::from_str(&raw).unwrap();
    doc.project_id = project_id.into();
    doc.document_id = "doc-e2e-001".into();
    doc.version = 1;
    doc.created_by = REVIEWER.into();
    doc.created_at = now;
    doc.platform_targets = vec!["ios".into(), "android".into()];

    let base = doc.pages[0].clone();
    let mut pages = Vec::new();
    for platform in ["ios", "android"] {
        let mut page = base.clone();
        page.page_id = format!("page-{platform}");
        page.name = format!("Checkout {platform}");
        page.platform = platform.into();
        page.root.node_id = format!("root-{platform}");
        page.root.states = required_states();
        for (index, child) in page.root.children.iter_mut().enumerate() {
            child.node_id = format!("{platform}-node-{index}");
        }
        // An image node on the iOS page carries the authorized fixture asset into the bundle.
        if platform == "ios" {
            let mut image = page.root.children[0].clone();
            image.node_id = "image-e2e-001".into();
            image.name = "Fixture Screenshot".into();
            image.kind = NodeKind::Image;
            image.text_content = None;
            image.style = None;
            image.layout = None;
            image.accessibility = None;
            image.states.clear();
            image.interactions.clear();
            image.children.clear();
            image.asset_ref = Some(asset_id.into());
            page.root.children.push(image);
        }
        pages.push(page);
    }
    doc.pages = pages;
    doc
}

#[test]
fn full_e2e_on_clean_profile() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("diw.sqlite");
    let ws = Workspace::open(&db, &migrations_dir()).unwrap();
    let assets =
        AssetStore::open(dir.path().join("objects"), StoreConfig::new(NAMESPACE)).unwrap();
    let now = Utc::now();

    // 1. Project + brief.
    let project = ws.create_project("Phase 7 E2E").unwrap();
    let brief = ws
        .save_brief(
            &project.id,
            REVIEWER,
            vec!["Synthetic checkout flow fixture is owned by the project".into()],
            vec!["Dark mode may be preferred".into()],
            vec!["Final platform list is not confirmed".into()],
            None,
        )
        .unwrap();
    assert_eq!(brief.version, 1);

    // 2. User-selected import manifest honors the fixture's declared rights.
    let bytes = fixture_bytes();
    let input = fixture_import_input(&bytes);
    let declared = ws
        .declare_import("file_list", vec![input.clone()], None)
        .unwrap();
    assert_eq!(declared.status, ImportStatus::Queued);
    assert_eq!(declared.files.len(), 1);
    assert_eq!(declared.files[0].toggles.get("index_text"), Some(&false));
    let completed = ws.run_import(&declared.id).unwrap();
    assert_eq!(completed.status, ImportStatus::Completed);
    assert_eq!(completed.processed_files, 1);

    // 3. Register the authorized asset in the object store + rights table.
    let asset = register_asset(&ws, &assets, now, &bytes);

    // A later declaration with the same SHA-256 is reported as a duplicate, not re-imported.
    let dup = ws.declare_import("file_list", vec![input], None).unwrap();
    assert_eq!(dup.files[0].disposition.as_str(), "duplicate");

    // 4. Library search: the user-owned note is indexed, the image asset is not (rights gate).
    let note = LibraryRecord {
        entity_type: "screen".into(),
        entity_id: "screen-e2e-001".into(),
        title: "Checkout Flow".into(),
        body: "User-owned review note about the checkout screen".into(),
        tags: vec!["checkout".into()],
        provenance: serde_json::json!({"source": "e2e human note"}),
        rights_state: "approved".into(),
        can_index_text: true,
        confidence: 1.0,
        policy_snapshot_id: Some(POLICY_ID.into()),
        updated_at: now,
    };
    upsert_document(ws.store(), &note).unwrap();
    let asset_doc = LibraryRecord {
        entity_type: "asset".into(),
        entity_id: ASSET_ID.into(),
        title: "Fixture Screenshot".into(),
        body: "Synthetic screenshot body text".into(),
        tags: vec!["fixture".into()],
        provenance: serde_json::json!({"source": "fixture-authorization-2026-12-20"}),
        rights_state: "approved".into(),
        can_index_text: false,
        confidence: 0.9,
        policy_snapshot_id: Some(POLICY_ID.into()),
        updated_at: now,
    };
    upsert_document(ws.store(), &asset_doc).unwrap();
    rebuild_index(ws.store()).unwrap();

    let query = |text: &str| LibraryQuery {
        text: Some(text.into()),
        ..LibraryQuery::default()
    };
    let hits = ws.library_search(&query("Checkout"), None, 20).unwrap();
    assert_eq!(hits.items.len(), 1);
    assert_eq!(hits.items[0].entity_id, "screen-e2e-001");
    let hidden = ws.library_search(&query("Screenshot"), None, 20).unwrap();
    assert!(hidden.items.is_empty(), "non-indexable asset must not be searchable");
    let shown = detail(ws.store(), "asset", ASSET_ID).unwrap();
    assert_eq!(shown.rights_state, "approved");
    assert_eq!(shown.confidence, 0.9);
    assert!(shown.provenance["source"].is_string());

    // 5. Vision observation -> human verification -> verified fact.
    let observations = ObservationService::new(ws.store(), Box::new(FixedClock(now)));
    let observation = observations
        .record_observation(
            "screen-e2e-001",
            EntityKind::Screen,
            "e2e-fixture-vision",
            "synthetic-v1",
            ASSET_ID,
            serde_json::json!({"title": "Checkout Flow", "tags": ["checkout"]}),
            0.88,
        )
        .unwrap();
    let size = ImageSize::new(1000, 800).unwrap();
    let region = observations
        .add_region(
            &observation.id,
            None,
            BoundingBox::new(10.0, 20.0, 300.0, 120.0, CoordinateSpace::ImagePixels, size).unwrap(),
            "checkout-card",
            0.86,
        )
        .unwrap();
    assert_eq!(region.label, "checkout-card");
    // Machine observation cannot self-verify.
    let rejected = observations
        .verify(&observation.id, SubjectType::AgentHost, "agent-e2e", None)
        .unwrap_err();
    assert!(matches!(rejected, AppError::Forbidden(_)));
    observations
        .verify(&observation.id, SubjectType::HumanUser, REVIEWER, Some("reviewed".into()))
        .unwrap();
    let fact = observations
        .record_verified_fact(&observation.id, "title", serde_json::json!("Checkout Flow"), 0.99)
        .unwrap();
    assert_eq!(fact.key, "title");

    // 6. Direction proposal (agent) -> human approval; token draft -> approval.
    let directions = DirectionService::new(ws.store(), Box::new(FixedClock(now)));
    let proposal = directions
        .propose(
            project.id.as_str(),
            "Calm checkout".into(),
            "Structured minimal cards with clear primary action".into(),
            vec!["Fixture uses a clear primary action".into()],
            vec!["Dark mode may be preferred".into()],
            vec![Inference {
                inference_id: "inf-1".into(),
                statement: "A single primary action reduces checkout friction".into(),
                confidence: 0.7,
                evidence_refs: vec![observation.id.clone()],
                gap_reason: None,
            }],
            vec![DirectionDecision {
                decision_id: "dec-1".into(),
                statement: "Keep one primary action per screen".into(),
                evidence_refs: vec![observation.id.clone()],
                evidence_gap_reason: None,
            }],
            vec![],
            None,
            "agent:designer",
        )
        .unwrap();
    let denied = directions.approve(&proposal.id, "agent:designer").unwrap_err();
    assert!(matches!(denied, AppError::Forbidden(_)));
    let approved = directions.approve(&proposal.id, REVIEWER).unwrap();
    assert_eq!(approved.status.as_str(), "approved");

    let tokens = TokenService::new(ws.store());
    let token = DesignToken::new(
        "color-primary",
        "color.primary",
        TokenType::Color,
        TokenValue::color("#2457D6").unwrap(),
        TokenStatus::Draft,
    )
    .unwrap();
    let set = TokenSet {
        project_id: project.id.as_str().into(),
        version: 1,
        tokens: vec![token],
        consumers: vec![],
        approved: false,
    };
    tokens.save_draft(set).unwrap();
    let approved_set = tokens
        .approve(project.id.as_str(), 1, REVIEWER)
        .unwrap();
    assert!(approved_set.approved);

    // 7. Store validated IR + record the active design baseline (service API, no SQL writes).
    let doc = ir_document(project.id.as_str(), asset.id.as_str(), now);
    let snapshot_hash = "a".repeat(64);
    let ir_record = {
        let conn = ws.store().conn();
        let ir = IrStore::new(&conn);
        let record = ir.insert(&doc).unwrap();
        ir.record_baseline(
            "baseline-e2e-001",
            project.id.as_str(),
            &record.id,
            None,
            Some(&snapshot_hash),
            REVIEWER,
            now,
        )
        .unwrap();
        record
    };
    assert_eq!(ir_record.content_hash.len(), 64);

    // 8. Export the handoff bundle and verify it through the CLI adapter.
    let bundle_root = dir.path().join("bundles");
    std::fs::create_dir_all(&bundle_root).unwrap();
    let outcome = {
        let conn = Connection::open(&db).unwrap();
        let exporter = HandoffExporter {
            bundle_root: bundle_root.clone(),
            asset_store: &assets,
            asset_namespace: NAMESPACE.into(),
        };
        exporter
            .export(
                &conn,
                ws.store(),
                &ExportRequest {
                    project_id: project.id.as_str().into(),
                    handoff_id: "handoff-e2e-001".into(),
                    baseline_id: "baseline-e2e-001".into(),
                    version: VersionPolicy::Next,
                    created_by: REVIEWER.into(),
                    now,
                },
            )
            .unwrap()
    };
    assert_eq!(outcome.version, 1);
    assert_eq!(outcome.manifest.project_id, project.id.as_str());
    assert_eq!(outcome.manifest.design_baseline_id, "baseline-e2e-001");
    assert_eq!(outcome.manifest.design_ir_hash, ir_record.content_hash);
    assert!(outcome.manifest.artifacts.iter().any(|a| a.role == "design_ir"));
    assert!(outcome.manifest.artifacts.iter().any(|a| a.role == "asset"));

    let bundle_bytes = std::fs::read(&outcome.bundle_path).unwrap();
    assert_eq!(di_handoff::sha256_hex(&bundle_bytes), outcome.bundle_sha256);
    let contents = read_bundle(&bundle_bytes).unwrap();
    assert_eq!(contents.manifest.project_id, project.id.as_str());
    assert_eq!(contents.manifest.artifacts.len(), outcome.manifest.artifacts.len());

    let cli_dir = dir.path().join("cli-data");
    std::fs::create_dir_all(&cli_dir).unwrap();
    std::fs::write(cli_dir.join("handoff-e2e-001.zip"), &bundle_bytes).unwrap();
    let cli = di_cli::Cli {
        command: di_cli::Command::HandoffVerify {
            name: "handoff-e2e-001".into(),
        },
        json: true,
    };
    let verified = di_cli::run(&cli, &cli_dir).unwrap();
    assert_eq!(verified["verified"], true);
    assert_eq!(verified["command"], "handoff.verify");
    assert_eq!(verified["artifacts"], contents.files.len());

    // 9. Reopen the profile: project, brief, asset rights, IR and bundle survive.
    drop(ws);
    let reopened = Workspace::open(&db, &migrations_dir()).unwrap();
    let (loaded_project, loaded_brief) = reopened.workspace(&project.id).unwrap();
    assert_eq!(loaded_project.name, "Phase 7 E2E");
    assert_eq!(loaded_brief.unwrap().facts.len(), 1);
    let stored = reopened
        .store()
        .get_asset_rights(&AssetId::parse(ASSET_ID).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(stored.origin, OriginKind::UserOwned);
    let loaded_direction = reopened.directions().get(&proposal.id).unwrap();
    assert_eq!(loaded_direction.status.as_str(), "approved");
    assert_eq!(loaded_direction.approved_by.as_deref(), Some(REVIEWER));
    let loaded_tokens = reopened.tokens().version(project.id.as_str(), 1).unwrap();
    assert!(loaded_tokens.approved);
    assert!(outcome.bundle_path.is_file());
    let summary = serde_json::json!({
        "project": project.id.as_str(),
        "baseline": "baseline-e2e-001",
        "ir_hash": ir_record.content_hash,
        "bundle_sha256": outcome.bundle_sha256,
        "bundle_bytes": outcome.bundle_bytes,
        "artifacts": outcome.manifest.artifacts.len(),
        "fixture_sha256": fixture_digest(),
    });
    println!("E2E_SUMMARY={summary}");
}

#[test]
fn restart_recovery_e2e() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("diw.sqlite");
    let migrations = migrations_dir();
    let bytes = fixture_bytes();

    let (project_id, batch_id) = {
        let ws = Workspace::open(&db, &migrations).unwrap();
        let project = ws.create_project("Restart E2E").unwrap();
        ws.save_brief(
            &project.id,
            REVIEWER,
            vec!["Persistence must survive restart".into()],
            vec![],
            vec![],
            None,
        )
        .unwrap();
        let batch = ws
            .declare_import("file_list", vec![fixture_import_input(&bytes)], None)
            .unwrap();
        // Mark running and drop the "process" before completion (interrupted import).
        let imports = di_application::phase2::ImportService::new(
            ws.store(),
            Box::new(di_application::SystemClock),
        );
        imports.mark_running(&batch.id).unwrap();
        (project.id, batch.id)
    };

    // New process: interrupted running batch returns to queued and can be completed.
    let ws = Workspace::open(&db, &migrations).unwrap();
    let recovered = ws.restore_imports_after_restart().unwrap();
    let batch = recovered
        .iter()
        .find(|b| b.id == batch_id)
        .expect("interrupted batch is recovered");
    assert_eq!(batch.status, ImportStatus::Queued);
    let done = ws.run_import(&batch_id).unwrap();
    assert_eq!(done.status, ImportStatus::Completed);

    let (project, brief) = ws.workspace(&project_id).unwrap();
    assert_eq!(project.name, "Restart E2E");
    assert_eq!(brief.unwrap().facts.len(), 1);
    let reloaded = ws.import_batch(&batch_id).unwrap();
    assert_eq!(reloaded.status, ImportStatus::Completed);
    println!("RESTART_SUMMARY={{\"project\":\"{}\",\"batch\":\"{}\",\"status\":\"completed\"}}", project.id.as_str(), batch_id);
}

#[test]
fn policy_revocation_e2e() {
    let dir = tempfile::tempdir().unwrap();
    let migrations = migrations_dir();
    let store = SqliteStore::open(&dir.path().join("diw.sqlite"), &migrations).unwrap();
    let now = Utc::now();
    let app = Application::new(store, Box::new(FixedClock(now)));

    // Seed a project, an owned source with full rights and a grant for the reviewer.
    let project_id = ProjectId::parse("prj-revoke-e2e").unwrap();
    app.store()
        .insert_project(project_id.as_str(), "Revocation E2E", now)
        .unwrap();
    let policy = owned_policy(now, true);
    app.store()
        .insert_source(&policy.source_id, "Owned source", "local", "read", now)
        .unwrap();
    app.store().insert_policy(&policy).unwrap();
    let assets =
        AssetStore::open(dir.path().join("objects"), StoreConfig::new(NAMESPACE)).unwrap();
    let bytes = fixture_bytes();
    let stored = assets.put(NAMESPACE, "revoke.png", &bytes).unwrap();
    app.store()
        .insert_asset(&AssetRow {
            id: AssetId::parse(ASSET_ID).unwrap(),
            sha256: Sha256Digest::parse(stored.digest.as_str()).unwrap(),
            relative_path: "revoke.png".into(),
            mime_type: "image/png".into(),
            size_bytes: bytes.len() as u64,
            origin_kind: OriginKind::UserOwned,
            policy_snapshot_id: Some(policy.id.clone()),
            retention_until: None,
            policy_invalidated_at: None,
            rights_state: "approved".into(),
            source_id: Some(policy.source_id.clone()),
            created_at: now,
        })
        .unwrap();
    for (grant_id, capability, action) in [
        ("grant-e2e-read", "asset.read", "*"),
        ("grant-e2e-revoke", "source.revoke", "revoke"),
    ] {
        app.store()
            .insert_grant(
                &Grant {
                    id: GrantId::parse(grant_id).unwrap(),
                    subject_type: SubjectType::HumanUser,
                    subject_id: REVIEWER.into(),
                    capability: capability.into(),
                    resource_scope: "*".into(),
                    action: action.into(),
                    expires_at: Some(now + Duration::days(30)),
                    revoked_at: None,
                },
                "owner-e2e",
                now,
            )
            .unwrap();
    }

    // The reviewer can use and export the asset before revocation.
    let asset_id = AssetId::parse(ASSET_ID).unwrap();
    app.check_asset_access(SubjectType::HumanUser, REVIEWER, &asset_id, Operation::Display, None)
        .unwrap();
    app.check_asset_access(SubjectType::HumanUser, REVIEWER, &asset_id, Operation::Export, None)
        .unwrap();

    // Revoke the source through the Application facade.
    let source_id = SourceId::parse(SOURCE_ID).unwrap();
    let outcome = app
        .revoke_source(
            SubjectType::HumanUser,
            REVIEWER,
            &source_id,
            Some("req-e2e-revoke".into()),
        )
        .unwrap();
    assert_eq!(outcome.affected_assets, 1);
    assert_eq!(outcome.outbox_ids.len(), 3);
    assert!(!outcome.audit_id.is_empty());

    // Effective access is denied and the asset rights record is invalidated.
    let denied = app
        .check_asset_access(SubjectType::HumanUser, REVIEWER, &asset_id, Operation::Display, None)
        .unwrap_err();
    assert!(matches!(denied, AppError::PolicyBlocked(_)), "unexpected: {denied:?}");
    let rights = app.store().get_asset_rights(&asset_id).unwrap().unwrap();
    assert!(rights.policy_invalidated_at.is_some());
    let policy_after = app
        .store()
        .get_policy(&policy.id)
        .unwrap()
        .unwrap();
    assert_eq!(policy_after.status, PolicyStatus::Revoked);

    // An ungranted subject cannot revoke (capability check stays enforced).
    let forbidden = app
        .revoke_source(
            SubjectType::HumanUser,
            "intruder-e2e",
            &source_id,
            Some("req-e2e-intruder".into()),
        )
        .unwrap_err();
    assert!(matches!(forbidden, AppError::Forbidden(_)));
    println!(
        "REVOCATION_SUMMARY={{\"affected_assets\":{},\"outbox\":{},\"audit\":\"{}\"}}",
        outcome.affected_assets,
        outcome.outbox_ids.len(),
        outcome.audit_id
    );
}

#[test]
fn penpot_real_integration() {
    if std::env::var("DIW_LIVE_PENPOT").as_deref() != Ok("1") {
        eprintln!("SKIP: DIW_LIVE_PENPOT=1 not set; live Penpot integration not executed");
        return;
    }
    let root = repo_root();
    let python = std::env::var("DIW_PYTHON")
        .unwrap_or_else(|_| root.join(".venv/bin/python").to_string_lossy().into_owned());
    let file = std::env::var("DIW_PENPOT_FILE_ID").unwrap_or_else(|_| {
        std::fs::read_to_string("/tmp/diw-penpot/phase5-file-id.txt")
            .expect("phase5 live file id")
            .trim()
            .to_string()
    });
    let bridge = di_penpot::bridge::ScriptBridge::new(
        vec![
            python,
            root.join("tests/penpot/live_bridge.py")
                .to_string_lossy()
                .into_owned(),
        ],
        file.clone(),
    );
    let session = di_penpot::inspect::session_ref(
        "sess-e2e",
        "http://localhost:9001",
        &file,
        "project-e2e",
        "diw.penpot.session.sess-e2e",
    );
    let gateway = di_penpot::inspect::Gateway::connect(bridge, session)
        .expect("connect to live Penpot through the MCP bridge");
    let version = gateway.version().to_string();
    assert_eq!(version, "2.18.7", "unexpected live Penpot version");

    // Read-only inspection of the live page twice: the snapshot hash must stay stable.
    let before = gateway.inspect_page(Some("DIW P5")).expect("inspect live page");
    let again = gateway.inspect_page(Some("DIW P5")).expect("inspect live page again");
    assert_eq!(before.snapshot_hash, again.snapshot_hash);
    assert!(before.shapes.iter().any(|s| s.node_id.as_deref() == Some("frame-p5-1")));
    assert!(before.shapes.iter().any(|s| s.node_id.as_deref() == Some("rect-p5-1")));

    // Export the live shape through the plugin and confirm hashed bytes come back.
    let existing = before
        .by_node_id("rect-p5-1")
        .expect("P5 rect present in live page")
        .node_ref
        .clone();
    let png = gateway.bridge().export_shape(&existing).expect("export live shape");
    let sha = png["sha256"].as_str().expect("export sha256").to_string();
    assert_eq!(sha.len(), 64);
    assert!(png["bytes"].as_u64().unwrap_or(0) > 0);

    println!(
        "PENPOT_LIVE_SUMMARY={{\"version\":\"{}\",\"file\":\"{}\",\"page\":\"{}\",\"shapes\":{},\"snapshot_hash\":\"{}\",\"rect_export_sha256\":\"{}\"}}",
        version,
        file,
        before.page_name,
        before.shapes.len(),
        before.snapshot_hash,
        sha
    );
}
