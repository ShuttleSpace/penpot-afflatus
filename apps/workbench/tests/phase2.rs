use chrono::{Duration, Utc};
use di_api::{parse_if_match, ApiError, LibraryApi, LibrarySearchRequest, ProjectApi};
use di_application::phase2::{ImportService, ImportStatus, ManifestFile, ProjectService};
use di_application::{AppError, SystemClock};
use di_domain::{EntityKind, OperationFlags, OriginKind, Sha256Digest, SubjectType};
use di_retrieval::{
    detail, search, timed_search, upsert_document, LibraryQuery, LibraryRecord, LibrarySort,
};
use di_workbench::phase2::Workspace;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

fn workspace() -> Workspace {
    Workspace::in_memory(&migrations_dir()).unwrap()
}

fn digest(value: u64) -> String {
    format!("{value:064x}")
}

fn flags(index_text: bool) -> OperationFlags {
    OperationFlags {
        can_display: true,
        can_store_metadata: true,
        can_index_text: index_text,
        ..OperationFlags::default()
    }
}

fn input(
    path: &str,
    sha: u64,
    rights: OriginKind,
    index_text: bool,
) -> di_application::phase2::ImportFileInput {
    di_application::phase2::ImportFileInput {
        path: path.to_string(),
        sha256: Sha256Digest::parse(digest(sha)).unwrap(),
        size_bytes: 128,
        rights,
        permissions: flags(index_text),
        evidence: "rights evidence: user supplied".to_string(),
    }
}

fn record(
    entity_type: &str,
    entity_id: &str,
    title: &str,
    body: &str,
    updated_at: chrono::DateTime<Utc>,
) -> LibraryRecord {
    LibraryRecord {
        entity_type: entity_type.to_string(),
        entity_id: entity_id.to_string(),
        title: title.to_string(),
        body: body.to_string(),
        tags: vec!["design".to_string()],
        provenance: serde_json::json!({"source": "fixture", "url": "https://example.invalid/source"}),
        rights_state: "user_owned".to_string(),
        can_index_text: true,
        confidence: 0.9,
        policy_snapshot_id: None,
        updated_at,
    }
}

#[test]
fn project_use_case_integration() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("workspace.db");
    let migrations = migrations_dir();

    let (id, second) = {
        let ws = Workspace::open(&db_path, &migrations).unwrap();
        let created = ws.create_project("DIW Project").unwrap();
        assert_eq!(created.version, 1);
        assert_eq!(created.status.as_str(), "draft");
        let renamed = ws.rename_project(&created.id, "DIW Renamed", 1).unwrap();
        assert_eq!(renamed.name, "DIW Renamed");
        assert_eq!(renamed.version, 2);
        let archived = ws.archive_project(&created.id, 2).unwrap();
        assert_eq!(archived.status.as_str(), "archived");
        assert_eq!(archived.version, 3);
        let restored = ws.restore_project(&created.id, 3).unwrap();
        assert_eq!(restored.status.as_str(), "draft");
        assert_eq!(restored.version, 4);
        (restored.id.clone(), restored)
    };

    // Reopen the persisted database: project and latest version survive a restart.
    let ws = Workspace::open(&db_path, &migrations).unwrap();
    let (loaded, brief) = ws.workspace(&id).unwrap();
    assert!(brief.is_none());
    assert_eq!(loaded, second);
    assert_eq!(loaded.name, "DIW Renamed");
    assert_eq!(loaded.version, 4);
}

#[test]
fn brief_version_conflict() {
    let ws = workspace();
    let project = ws.create_project("Brief Project").unwrap();

    let brief = ws
        .save_brief(
            &project.id,
            "designer-1",
            vec!["users are designers".into()],
            vec!["dark mode may be preferred".into()],
            vec!["target platform not confirmed".into()],
            None,
        )
        .unwrap();
    assert_eq!(brief.version, 1);
    assert_eq!(brief.updated_by, "designer-1");
    assert_eq!(brief.facts, vec!["users are designers".to_string()]);
    assert_eq!(
        brief.assumptions,
        vec!["dark mode may be preferred".to_string()]
    );
    assert_eq!(
        brief.unknowns,
        vec!["target platform not confirmed".to_string()]
    );

    let updated = ws
        .save_brief(
            &project.id,
            "designer-2",
            vec!["users are designers".into()],
            vec!["dark mode may be preferred".into()],
            vec![
                "target platform not confirmed".into(),
                "brand palette unknown".into(),
            ],
            Some(1),
        )
        .unwrap();
    assert_eq!(updated.version, 2);

    // A stale If-Match must not overwrite the newer brief.
    let err = ws
        .save_brief(
            &project.id,
            "designer-3",
            vec!["stale write".into()],
            vec![],
            vec![],
            Some(1),
        )
        .unwrap_err();
    assert!(matches!(err, AppError::Conflict(_)));
    let persisted = ws.workspace(&project.id).unwrap().1.unwrap();
    assert_eq!(persisted.version, 2);
    assert_eq!(persisted.updated_by, "designer-2");

    // Categories are non-overlapping and missing expected version on update is refused.
    let overlap = ws
        .save_brief(
            &project.id,
            "designer-2",
            vec!["same".into()],
            vec!["same".into()],
            vec![],
            Some(2),
        )
        .unwrap_err();
    assert!(matches!(overlap, AppError::Validation(_)));
    let missing_precondition = ws
        .save_brief(
            &project.id,
            "designer-2",
            vec!["x".into()],
            vec![],
            vec![],
            None,
        )
        .unwrap_err();
    assert!(matches!(missing_precondition, AppError::Conflict(_)));
}

#[test]
fn api_contract_tests() {
    assert_eq!(parse_if_match(Some("1")).unwrap(), 1);
    assert_eq!(parse_if_match(Some("\"7\"")).unwrap(), 7);
    assert_eq!(parse_if_match(Some("W/\"3\"")).unwrap(), 3);
    assert_eq!(parse_if_match(None).unwrap_err().status, 428);
    assert_eq!(
        parse_if_match(Some("not-a-number")).unwrap_err().status,
        400
    );
    assert_eq!(parse_if_match(Some("0")).unwrap_err().status, 400);
    assert_eq!(parse_if_match(Some("-1")).unwrap_err().status, 400);

    let ws = workspace();
    let api = ProjectApi::new(ProjectService::new(ws.store(), Box::new(SystemClock)));
    let dto = api
        .create(di_contracts::CreateProjectRequest {
            name: "API Project".into(),
            platforms: vec![],
        })
        .unwrap();
    assert_eq!(dto.version, 1);
    assert_eq!(dto.status, di_contracts::ProjectStatusDto::Draft);

    let missing_if_match = api.rename(dto.id.as_str(), "Nope", None).unwrap_err();
    assert_eq!(missing_if_match.status, 428);
    assert_eq!(missing_if_match.code, "PRECONDITION_REQUIRED");

    let renamed = api
        .rename(dto.id.as_str(), "API Renamed", Some("\"1\""))
        .unwrap();
    assert_eq!(renamed.name, "API Renamed");
    assert_eq!(renamed.version, 2);

    let stale = api
        .rename(dto.id.as_str(), "Stale", Some("\"1\""))
        .unwrap_err();
    assert_eq!(stale.status, 409);
    assert_eq!(stale.code, "CONFLICT");

    let archived = api.archive(dto.id.as_str(), Some("2")).unwrap();
    assert_eq!(archived.status, di_contracts::ProjectStatusDto::Archived);
    assert_eq!(api.get(dto.id.as_str()).unwrap().name, "API Renamed");

    // Domain validation maps to a client-visible 422 contract.
    let invalid = api
        .create(di_contracts::CreateProjectRequest {
            name: " padded ".into(),
            platforms: vec![],
        })
        .unwrap_err();
    assert_eq!(invalid.status, 422);
    assert_eq!(invalid.code, "VALIDATION_ERROR");

    let denied = api.confirm_penpot_write("designer-1", false).unwrap_err();
    assert_eq!(denied.status, 403);
    api.confirm_penpot_write("designer-1", true).unwrap();
    let actor_denied = api.confirm_penpot_write("", true).unwrap_err();
    assert_eq!(actor_denied.status, 403);
}

#[test]
fn import_manifest_tests() {
    let ws = workspace();
    let batch = ws
        .declare_import(
            "selected_files",
            vec![
                input("a.png", 1, OriginKind::UserOwned, true),
                input("b.png", 1, OriginKind::UserOwned, true), // duplicate hash in same selection
                input("c.png", 2, OriginKind::Unknown, false),
                input("d.png", 3, OriginKind::OpenLicensed, false),
            ],
            None,
        )
        .unwrap();
    assert_eq!(batch.total_files, 4);
    assert_eq!(batch.status, ImportStatus::Queued);
    assert_eq!(
        batch.files[0].disposition,
        di_application::phase2::ImportDisposition::Pending
    );
    assert_eq!(
        batch.files[1].disposition,
        di_application::phase2::ImportDisposition::Duplicate
    );
    assert_eq!(
        batch.files[2].disposition,
        di_application::phase2::ImportDisposition::Quarantined
    );
    assert_eq!(
        batch.files[3].disposition,
        di_application::phase2::ImportDisposition::Pending
    );
    assert_eq!(Workspace::quarantined_count(&batch), 1);
    assert_eq!(batch.files[0].evidence, "rights evidence: user supplied");

    // Only explicitly selected files are represented; no directory scan occurs.
    let reloaded = ws.import_batch(&batch.id).unwrap();
    assert_eq!(reloaded.files.len(), 4);
    assert_eq!(reloaded.queued_files(), 2);
    assert_eq!(reloaded.quarantined_files(), 1);
}

#[test]
fn quarantine_policy_tests() {
    let ws = workspace();
    let batch = ws
        .declare_import(
            "selected_files",
            vec![
                input("unknown.bin", 10, OriginKind::Unknown, true),
                input("transient.bin", 11, OriginKind::TransientExternal, true),
                input("owned.bin", 12, OriginKind::UserOwned, false),
            ],
            None,
        )
        .unwrap();
    assert_eq!(Workspace::quarantined_count(&batch), 2);
    assert_eq!(
        batch.files[0].disposition,
        di_application::phase2::ImportDisposition::Quarantined
    );
    assert_eq!(
        batch.files[1].disposition,
        di_application::phase2::ImportDisposition::Quarantined
    );
    assert_eq!(
        batch.files[2].disposition,
        di_application::phase2::ImportDisposition::Pending
    );

    // Per-operation permission toggles are recorded independently in the manifest.
    let toggles = ManifestFile::permission_toggles(&batch.files[2].permissions);
    assert_eq!(toggles["display"], true);
    assert_eq!(toggles["store_metadata"], true);
    assert_eq!(toggles["index_text"], false);
    assert_eq!(toggles["embed"], false);
    assert_eq!(batch.files[0].evidence, "rights evidence: user supplied");

    // Missing rights evidence is rejected before any manifest is stored.
    let mut missing_evidence = input("owned2.bin", 13, OriginKind::UserOwned, true);
    missing_evidence.evidence = "  ".into();
    let err = ws
        .declare_import("selected_files", vec![missing_evidence], None)
        .unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));
}

#[test]
fn zip_safety_tests() {
    let ws = workspace();
    for bad in ["../evil.png", "a/../../evil.png", "/etc/passwd", "a\\b.png"] {
        let err = ws
            .declare_import(
                "selected_files",
                vec![input(bad, 20, OriginKind::UserOwned, true)],
                None,
            )
            .unwrap_err();
        assert!(
            matches!(err, AppError::Validation(_)),
            "path should be rejected: {bad}"
        );
    }
    let nested = ws
        .declare_import(
            "selected_files",
            vec![input("nested/file.png", 21, OriginKind::UserOwned, true)],
            None,
        )
        .unwrap();
    assert_eq!(nested.total_files, 1);

    // Staging dir guard refuses escaping directory names.
    let bad_stage = ws
        .declare_import(
            "selected_files",
            vec![input("file.png", 22, OriginKind::UserOwned, true)],
            Some(PathBuf::from("/tmp/not-stage")),
        )
        .unwrap_err();
    assert!(matches!(bad_stage, AppError::Validation(_)));
}

#[test]
fn ui_cancellation_restore_tests() {
    let ws = workspace();
    let stage = tempfile::Builder::new()
        .prefix("diw-stage-")
        .tempdir()
        .unwrap();
    let stage_path = stage.path().to_path_buf();

    let batch = ws
        .declare_import(
            "selected_files",
            vec![input("owned.png", 30, OriginKind::UserOwned, true)],
            Some(stage_path.clone()),
        )
        .unwrap();
    let failed = ws
        .fail_import(&batch.id, "disk temporarily unavailable")
        .unwrap();
    assert_eq!(failed.status, ImportStatus::Failed);
    assert_eq!(failed.attempt, 0);
    assert!(failed.error.is_some());

    let retried = ws.retry_import(&batch.id).unwrap();
    assert_eq!(retried.status, ImportStatus::Queued);
    assert_eq!(retried.attempt, 1);
    assert!(retried.error.is_none());
    let completed = ws.run_import(&batch.id).unwrap();
    assert_eq!(completed.status, ImportStatus::Completed);
    assert_eq!(completed.processed_files, 1);
    assert!(ws.cancel_import(&batch.id).is_err());

    // Cancelling an unfinished batch removes its staging directory once.
    let stage2 = tempfile::Builder::new()
        .prefix("diw-stage-")
        .tempdir()
        .unwrap();
    std::fs::write(stage2.path().join("partial.tmp"), b"partial").unwrap();
    let batch2 = ws
        .declare_import(
            "selected_files",
            vec![input("owned2.png", 31, OriginKind::UserOwned, true)],
            Some(stage2.path().to_path_buf()),
        )
        .unwrap();
    let cancelled = ws.cancel_import(&batch2.id).unwrap();
    assert_eq!(cancelled.status, ImportStatus::Cancelled);
    assert!(!stage2.path().exists());
    assert!(ws.cancel_import(&batch2.id).is_err());

    // A batch left running by a crashed UI returns to queued after restart.
    let stage3 = tempfile::Builder::new()
        .prefix("diw-stage-")
        .tempdir()
        .unwrap();
    let batch3 = ws
        .declare_import(
            "selected_files",
            vec![input("owned3.png", 32, OriginKind::UserOwned, true)],
            Some(stage3.path().to_path_buf()),
        )
        .unwrap();
    let service = ImportService::new(ws.store(), Box::new(SystemClock));
    service.mark_running(&batch3.id).unwrap();
    assert_eq!(
        ws.import_batch(&batch3.id).unwrap().status,
        ImportStatus::Running
    );
    let recovered = ws.restore_imports_after_restart().unwrap();
    assert!(recovered
        .iter()
        .any(|b| b.id == batch3.id && b.status == ImportStatus::Queued));
    assert_eq!(
        ws.import_batch(&batch3.id).unwrap().status,
        ImportStatus::Queued
    );
    drop(stage3);
}

#[test]
fn fts_policy_filtering_tests() {
    let ws = workspace();
    let now = Utc::now();
    let mut indexable = record(
        "pattern",
        "pat-1",
        "Checkout flow",
        "button card modal",
        now,
    );
    upsert_document(ws.store(), &indexable).unwrap();

    let mut no_index = record(
        "pattern",
        "pat-2",
        "Checkout hidden",
        "button card modal",
        now,
    );
    no_index.can_index_text = false;
    upsert_document(ws.store(), &no_index).unwrap();

    indexable.entity_id = "pat-3".into();
    indexable.title = "Checkout alternate".into();
    indexable.rights_state = "quarantined".into();
    upsert_document(ws.store(), &indexable).unwrap();

    let query = LibraryQuery {
        text: Some("checkout".into()),
        rights_states: vec!["user_owned".into(), "open_licensed".into()],
        ..LibraryQuery::default()
    };
    let page = search(ws.store(), &query, None, 10).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].entity_id, "pat-1");

    let hidden = search(
        ws.store(),
        &LibraryQuery {
            text: Some("hidden".into()),
            ..LibraryQuery::default()
        },
        None,
        10,
    )
    .unwrap();
    assert!(hidden.items.is_empty());

    let quarantined = search(
        ws.store(),
        &LibraryQuery {
            text: Some("alternate".into()),
            ..LibraryQuery::default()
        },
        None,
        10,
    )
    .unwrap();
    assert!(quarantined.items.is_empty());

    // Rebuild projection keeps exactly the indexable rows.
    let rebuilt = di_retrieval::rebuild_index(ws.store()).unwrap();
    assert_eq!(rebuilt, 1); // only pat-1 is both indexable and rights-indexable
    let detail = detail(ws.store(), "pattern", "pat-1").unwrap();
    assert_eq!(detail.provenance["source"], "fixture");
    assert_eq!(detail.rights_state, "user_owned");
    assert!(detail.confidence > 0.8);
}

#[test]
fn pagination_stable_cursor_tests() {
    let ws = workspace();
    let base = Utc::now();
    for i in 1..=5 {
        let rec = record(
            "pattern",
            &format!("pat-{i}"),
            &format!("Pattern {i}"),
            "card button layout",
            base + Duration::seconds(i),
        );
        upsert_document(ws.store(), &rec).unwrap();
    }
    let query = LibraryQuery {
        sort: LibrarySort::UpdatedDesc,
        ..LibraryQuery::default()
    };
    let first = search(ws.store(), &query, None, 2).unwrap();
    assert_eq!(first.items.len(), 2);
    assert_eq!(first.items[0].entity_id, "pat-5");
    assert_eq!(first.items[1].entity_id, "pat-4");
    let cursor1 = first.next_cursor.clone().unwrap();

    let second = search(ws.store(), &query, Some(&cursor1), 2).unwrap();
    assert_eq!(
        second
            .items
            .iter()
            .map(|r| r.entity_id.as_str())
            .collect::<Vec<_>>(),
        vec!["pat-3", "pat-2"]
    );
    let cursor2 = second.next_cursor.clone().unwrap();
    let third = search(ws.store(), &query, Some(&cursor2), 2).unwrap();
    assert_eq!(
        third
            .items
            .iter()
            .map(|r| r.entity_id.as_str())
            .collect::<Vec<_>>(),
        vec!["pat-1"]
    );
    assert!(third.next_cursor.is_none());

    // Cursor is bound to filters/sort and cannot be reused across them.
    let other = LibraryQuery {
        entity_types: vec!["screen".into()],
        ..query.clone()
    };
    let mismatch = search(ws.store(), &other, Some(&cursor1), 2).unwrap_err();
    assert!(mismatches_validation(&mismatch, "CURSOR_BINDING_MISMATCH"));
    let other_sort = LibraryQuery {
        sort: LibrarySort::TitleAsc,
        ..query.clone()
    };
    let mismatch = search(ws.store(), &other_sort, Some(&cursor1), 2).unwrap_err();
    assert!(mismatches_validation(&mismatch, "CURSOR_BINDING_MISMATCH"));
    assert_eq!(
        search(ws.store(), &query, None, 0)
            .unwrap_err()
            .to_string()
            .contains("limit"),
        true
    );
}

fn mismatches_validation(err: &AppError, needle: &str) -> bool {
    matches!(err, AppError::Validation(message) if message.contains(needle))
}

#[test]
fn search_relevance_fixture() {
    let ws = workspace();
    let now = Utc::now();
    let docs = [
        record(
            "screen",
            "scr-1",
            "Inventory dashboard",
            "orders table and stock summary",
            now,
        ),
        record(
            "flow",
            "flow-1",
            "Restock flow",
            "dashboard alert opens an inventory drawer",
            now,
        ),
        record("style", "sty-1", "Neon style", "vibrant gradients", now),
        record(
            "asset",
            "asset-1",
            "Package icon",
            "inventory dashboard icon",
            now,
        ),
    ];
    for d in &docs {
        upsert_document(ws.store(), d).unwrap();
    }
    let page = search(
        ws.store(),
        &LibraryQuery {
            text: Some("inventory dashboard".into()),
            ..LibraryQuery::default()
        },
        None,
        10,
    )
    .unwrap();
    let ids = page
        .items
        .iter()
        .map(|r| r.entity_id.as_str())
        .collect::<Vec<_>>();
    assert!(ids.contains(&"scr-1"));
    assert!(ids.contains(&"flow-1"));
    assert!(ids.contains(&"asset-1"));
    assert!(!ids.contains(&"sty-1"));

    let filtered = search(
        ws.store(),
        &LibraryQuery {
            text: Some("inventory".into()),
            entity_types: vec!["screen".into(), "asset".into()],
            min_confidence_millionths: Some(850_000),
            tag: Some("design".into()),
            ..LibraryQuery::default()
        },
        None,
        10,
    )
    .unwrap();
    assert_eq!(filtered.items.len(), 2);
}

#[test]
fn large_dataset_benchmark() {
    let ws = workspace();
    let base = Utc::now();
    let count = 600usize;
    for i in 0..count {
        let rec = record(
            "asset",
            &format!("asset-{i:04}"),
            &format!("Asset {i}"),
            "screen card button flow style inventory dashboard package icon",
            base + Duration::seconds(i as i64),
        );
        upsert_document(ws.store(), &rec).unwrap();
    }
    let query = LibraryQuery {
        text: Some("inventory dashboard".into()),
        ..LibraryQuery::default()
    };
    let warm = search(ws.store(), &query, None, 20).unwrap();
    assert_eq!(warm.items.len(), 20);
    assert!(warm.next_cursor.is_some());

    let samples = 40usize;
    let mut timings = Vec::with_capacity(samples);
    let total_start = Instant::now();
    for _ in 0..samples {
        let (page, secs) = timed_search(ws.store(), &query, None, 20).unwrap();
        assert_eq!(page.items.len(), 20);
        timings.push(secs);
    }
    let elapsed = total_start.elapsed();
    timings.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median_ms = timings[samples / 2] * 1000.0;
    let p95_ms = timings[(samples * 95) / 100] * 1000.0;
    println!(
        "samples={count} query_runs={samples} median_ms={median_ms:.3} p95_ms={p95_ms:.3} total_ms={:.1}",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(median_ms < 250.0, "median query too slow: {median_ms}ms");
}

#[test]
fn entity_lifecycle_tests() {
    let ws = workspace();
    let obs = serde_json::json!({"buttons": 3, "screen": "home"});
    let machine = ws
        .record_machine_observation("screen-1", EntityKind::Screen, obs.clone(), 0.72)
        .unwrap();
    assert_eq!(machine.version, 1);
    assert_eq!(machine.verification_status.as_str(), "machine_extracted");
    assert!(machine.confirmed.is_none());

    let mut fields = BTreeMap::new();
    fields.insert("primary_action".into(), "checkout".into());
    let confirmed = ws
        .confirm_entity(
            "screen-1",
            "Checkout",
            vec!["commerce".into()],
            fields,
            "designer-1",
            1,
        )
        .unwrap();
    assert_eq!(confirmed.version, 2);
    assert_eq!(confirmed.verification_status.as_str(), "verified");
    assert_eq!(confirmed.updated_by, "designer-1");
    assert_eq!(confirmed.confirmed.as_ref().unwrap().title, "Checkout");
    assert_eq!(confirmed.machine_observation, obs);

    let rejected = ws.reject_entity("screen-1", "designer-2", 2).unwrap();
    assert_eq!(rejected.version, 3);
    assert_eq!(rejected.verification_status.as_str(), "rejected");

    let stale = ws.reject_entity("screen-1", "designer-2", 2).unwrap_err();
    assert!(matches!(stale, AppError::Conflict(_)));
}

#[test]
fn verification_separation_tests() {
    let ws = workspace();
    ws.record_machine_observation(
        "flow-1",
        EntityKind::Flow,
        serde_json::json!({"steps": 2}),
        0.5,
    )
    .unwrap();

    // A machine update never verifies the record or fabricates human confirmation.
    let machine = ws
        .record_machine_observation(
            "flow-1",
            EntityKind::Flow,
            serde_json::json!({"steps": 3}),
            0.61,
        )
        .unwrap();
    assert_eq!(machine.verification_status.as_str(), "machine_extracted");
    assert!(machine.confirmed.is_none());
    assert_eq!(machine.machine_observation["steps"], 3);

    // Only a human user may confirm; an agent host is rejected in the service.
    let service = di_application::phase2::KnowledgeService::new(ws.store(), Box::new(SystemClock));
    let forbidden = service
        .confirm_entity(
            "flow-1",
            SubjectType::AgentHost,
            "agent-runner",
            "Auto verified",
            vec![],
            BTreeMap::new(),
            1,
        )
        .unwrap_err();
    assert!(matches!(forbidden, AppError::Forbidden(_)));
    assert_eq!(
        ws.library_search(&LibraryQuery::default(), None, 1)
            .unwrap()
            .items
            .len(),
        0
    );

    let confirmed = ws
        .confirm_entity(
            "flow-1",
            "Checkout flow",
            vec!["commerce".into()],
            BTreeMap::new(),
            "designer-1",
            1,
        )
        .unwrap();
    assert_eq!(confirmed.verification_status.as_str(), "verified");
    assert_eq!(
        confirmed.confirmed.as_ref().unwrap().actor_type,
        SubjectType::HumanUser
    );
    assert_eq!(confirmed.confirmed.as_ref().unwrap().actor_id, "designer-1");
}

#[test]
fn crud_integration() {
    let ws = workspace();
    ws.record_machine_observation("app-1", EntityKind::App, serde_json::json!({}), 0.8)
        .unwrap();
    ws.record_machine_observation("screen-a", EntityKind::Screen, serde_json::json!({}), 0.8)
        .unwrap();
    ws.record_machine_observation("screen-b", EntityKind::Screen, serde_json::json!({}), 0.8)
        .unwrap();

    let rel = ws
        .create_relationship("app-1", "screen-a", "contains", "designer-1")
        .unwrap();
    assert_eq!(rel.version, 1);
    assert!(rel.deleted_at.is_none());

    // Relationship endpoints must exist (foreign keys enforced).
    let invalid = ws
        .create_relationship("app-1", "missing", "contains", "designer-1")
        .unwrap_err();
    assert!(matches!(invalid, AppError::Validation(_)));

    let deleted = ws.delete_relationship(&rel.id, "designer-2").unwrap();
    assert!(deleted.deleted_at.is_some());
    assert_eq!(deleted.deleted_by.as_deref(), Some("designer-2"));

    let conn = ws.store().conn();
    let (relationship_count, audit_count, audit_action): (i64, i64, String) = conn
        .query_row(
            "SELECT
                (SELECT COUNT(*) FROM reference_relationships WHERE id = ?1),
                (SELECT COUNT(*) FROM audit_events WHERE resource_id = ?1),
                (SELECT action FROM audit_events WHERE resource_id = ?1 LIMIT 1)",
            rusqlite::params![rel.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(relationship_count, 1);
    assert_eq!(audit_count, 1);
    assert_eq!(audit_action, "reference_relationship.delete");
    drop(conn);

    // Deleting an already deleted relationship is a conflict, row retained.
    let twice = ws.delete_relationship(&rel.id, "designer-2").unwrap_err();
    assert!(matches!(twice, AppError::Conflict(_)));

    // Evidence link requires an existing evidence record and a curated reference.
    let audit = ws
        .link_evidence("app-1", "ev-missing", "designer-1")
        .unwrap_err();
    assert!(matches!(audit, AppError::Validation(_)));
    {
        let conn = ws.store().conn();
        conn.execute(
            "INSERT INTO evidence(id, claim, source_type, source_ref, captured_at, verification_status, confidence, created_at)
             VALUES ('ev-1', 'button size', 'manual', 'fixture', '2026-12-21T00:00:00Z', 'unverified', 0.5, '2026-12-21T00:00:00Z')",
            [],
        )
        .unwrap();
    }
    ws.link_evidence("app-1", "ev-1", "designer-1").unwrap();
    let conn = ws.store().conn();
    let links: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM reference_evidence_links WHERE entity_id='app-1' AND evidence_id='ev-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(links, 1);
    drop(conn);

    // Library API exposes the same store contract.
    let api_search = LibraryApi::search(
        ws.store(),
        LibrarySearchRequest {
            entity_types: vec!["app".into()],
            sort: "updated_desc".into(),
            limit: 5,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(api_search.items.is_empty()); // no library projection inserted yet
    let missing = detail(ws.store(), "app", "app-1").unwrap_err();
    assert!(matches!(missing, AppError::NotFound(_)));
}

#[test]
fn api_error_serializes_contract_fields() {
    let err = ApiError::from(AppError::Conflict("version mismatch".into()));
    assert_eq!(err.status, 409);
    assert_eq!(err.code, "CONFLICT");
    let json = serde_json::to_value(&err).unwrap();
    assert_eq!(json["status"], 409);
    assert_eq!(json["retryable"], false);
    let _ = Path::new(".");
}
