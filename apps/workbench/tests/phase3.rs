use chrono::{Duration, Utc};
use di_application::phase3::{
    AnalysisService, AnalysisSubmission, ObservationService, ReferenceLockRequest,
    ResearchBoardService,
};
use di_application::{AppError, FixedClock, SystemClock};
use di_domain::{
    validate_region_tree, AnalysisCapability, AssetId, BoundingBox, CoordinateSpace, EntityKind,
    ImageSize, OperationFlags, OriginKind, PolicySnapshotId, PolicyStatus, Region, SourceId,
    SourcePolicy, SubjectType,
};
use di_embedding::{deterministic_embedding, NoEmbeddingProvider};
use di_retrieval::phase3::{
    index_observation, index_research_result, rebuild_index, search, SearchMode, SearchRequest,
};
use di_retrieval::{upsert_document, LibraryRecord};
use di_storage::SqliteStore;
use di_vision::{
    CancelToken, Provider, ProviderError, ProviderOutput, ProviderRequest, RetryPolicy,
};
use di_workbench::phase2::Workspace;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration as StdDuration;

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

fn workspace() -> Workspace {
    Workspace::in_memory(&migrations_dir()).unwrap()
}

fn all_flags() -> OperationFlags {
    OperationFlags {
        can_display: true,
        can_analyze_transiently: true,
        can_store_metadata: true,
        can_persist_binary: true,
        can_cache: true,
        can_index_text: true,
        can_store_derived_summary: true,
        can_embed: true,
        can_export: true,
        requires_attribution: false,
        retention_ttl_seconds: 0,
    }
}

fn seed_policy(store: &SqliteStore, policy_id: &str, flags: OperationFlags) -> SourceId {
    let source_id = SourceId::parse(format!("src-{policy_id}")).unwrap();
    let now = Utc::now();
    store
        .insert_source(&source_id, "Phase 3 source", "folder", "reference", now)
        .unwrap();
    let policy = SourcePolicy {
        id: PolicySnapshotId::parse(policy_id).unwrap(),
        source_id: source_id.clone(),
        version: "v1".into(),
        origin: OriginKind::UserOwned,
        status: PolicyStatus::Active,
        permissions: flags,
        expires_at: Some(now + Duration::days(30)),
        revoked_at: None,
    };
    store.insert_policy(&policy).unwrap();
    source_id
}

fn revoke_policy(store: &SqliteStore, policy_id: &str) {
    store
        .conn()
        .execute(
            "UPDATE source_policies SET policy_status='revoked' WHERE id=?1",
            [policy_id],
        )
        .unwrap();
}

#[derive(Clone, Copy)]
enum ProviderMode {
    Success,
    Transient,
    Timeout,
    SlowCancel,
}

struct FakeProvider {
    capability: AnalysisCapability,
    mode: Arc<AtomicU8>,
    calls: Arc<AtomicUsize>,
}

impl Provider for FakeProvider {
    fn name(&self) -> &str {
        "fake-provider"
    }
    fn capability(&self) -> AnalysisCapability {
        self.capability
    }
    fn analyze(
        &self,
        _request: &ProviderRequest,
        cancel: &CancelToken,
    ) -> Result<ProviderOutput, ProviderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mode = self.mode.load(Ordering::SeqCst);
        if mode == 1 {
            return Err(ProviderError::Transient("temporary".into()));
        }
        if mode == 2 {
            std::thread::sleep(StdDuration::from_millis(250));
            return Err(ProviderError::Timeout);
        }
        if mode == 3 {
            while !cancel.is_cancelled() {
                std::thread::sleep(StdDuration::from_millis(5));
            }
            return Err(ProviderError::Cancelled);
        }
        let space = CoordinateSpace::ImagePixels;
        let size = ImageSize::new(1000, 800).unwrap();
        let bbox = BoundingBox::new(10.0, 20.0, 300.0, 120.0, space, size).unwrap();
        Ok(ProviderOutput {
            model: "fake-model-1".into(),
            payload: serde_json::json!({
                "title": "Announcement card",
                "text": "Hero copy with a call to action",
                "tags": ["homepage", "card"]
            }),
            confidence: 0.88,
            regions: vec![di_vision::ProviderRegion {
                label: "card".into(),
                bbox,
                confidence: 0.88,
                parent_index: None,
            }],
        })
    }
}

#[test]
fn phase3_provider_boundaries_policy_timeout_cancel_retry() {
    let ws = workspace();
    let project = ws.create_project("P3 Analysis").unwrap();
    let policy_id = "pol-p3-analysis";
    seed_policy(ws.store(), policy_id, all_flags());

    let calls = Arc::new(AtomicUsize::new(0));
    let mode = Arc::new(AtomicU8::new(0));
    let provider = FakeProvider {
        capability: AnalysisCapability::Vision,
        mode: mode.clone(),
        calls: calls.clone(),
    };
    let service = AnalysisService::new(
        ws.store(),
        provider,
        Box::new(FixedClock(Utc::now())),
        RetryPolicy::new(200, 1, 0),
    );
    let observations = ObservationService::new(ws.store(), Box::new(SystemClock));
    let submission = || {
        let mut s = AnalysisSubmission::new(
            project.id.as_str(),
            "screen-1",
            EntityKind::Screen,
            AnalysisCapability::Vision,
            "key-1",
            "local://image-1",
            "asset-1",
            policy_id,
        );
        s.metadata = serde_json::json!({"source": "test"});
        s
    };

    // Policy checked before submit; idempotency key returns the original task.
    let task = service.submit(submission()).unwrap();
    assert_eq!(task.status.as_str(), "queued");
    let duplicate = service.submit(submission()).unwrap();
    assert_eq!(duplicate.id, task.id);
    assert_eq!(service.list_tasks(project.id.as_str()).unwrap().len(), 1);

    // Policy revoked between submit and run blocks execution before the provider is called.
    revoke_policy(ws.store(), policy_id);
    let blocked = service.run(&task.id).unwrap_err();
    assert!(
        matches!(blocked, AppError::PolicyBlocked(_)),
        "unexpected: {blocked:?}"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(service.run(&task.id).is_err());
    // Restore the policy for the remaining scenarios.
    ws.store()
        .conn()
        .execute(
            "UPDATE source_policies SET policy_status='active' WHERE id=?1",
            [policy_id],
        )
        .unwrap();

    // Timeout maps to a timed-out task and no observation.
    mode.store(2, Ordering::SeqCst);
    let timed_task = service
        .submit({
            let mut s = submission();
            s.idempotency_key = "key-timeout".into();
            s.max_attempts = 1;
            s
        })
        .unwrap();
    let timeout = service.run(&timed_task.id).unwrap_err();
    assert!(matches!(timeout, AppError::Provider(_)));
    let timed = service.get_task(&timed_task.id).unwrap();
    assert_eq!(timed.status.as_str(), "timed_out");
    assert_eq!(timed.error.as_deref(), Some("PROVIDER_TIMEOUT"));
    assert!(observations
        .list_observations(Some("screen-1"))
        .unwrap()
        .is_empty());

    // Cancellation from another thread maps to cancelled and produces no observation.
    mode.store(3, Ordering::SeqCst);
    let cancel_task = service
        .submit({
            let mut s = submission();
            s.idempotency_key = "key-cancel".into();
            s
        })
        .unwrap();
    let token = CancelToken::new();
    let cancel_clone = token.clone();
    std::thread::spawn(move || {
        std::thread::sleep(StdDuration::from_millis(20));
        cancel_clone.cancel();
    });
    let cancelled = service
        .run_with_cancel(&cancel_task.id, &token)
        .unwrap_err();
    assert!(matches!(cancelled, AppError::Provider(_)));
    let cancelled_task = service.get_task(&cancel_task.id).unwrap();
    assert_eq!(cancelled_task.status.as_str(), "cancelled");
    assert_eq!(cancelled_task.error.as_deref(), Some("PROVIDER_CANCELLED"));

    // Retryable transient errors fail then retry succeeds; a successful run produces observation + region.
    mode.store(1, Ordering::SeqCst);
    let retry_task = service
        .submit({
            let mut s = submission();
            s.idempotency_key = "key-retry".into();
            s.max_attempts = 2;
            s
        })
        .unwrap();
    let failed = service.run(&retry_task.id).unwrap_err();
    assert!(matches!(failed, AppError::Provider(_)));
    assert_eq!(
        service.get_task(&retry_task.id).unwrap().status.as_str(),
        "failed"
    );
    assert!(calls.load(Ordering::SeqCst) >= 3); // timeout + cancel + transient attempt(s)
    mode.store(0, Ordering::SeqCst);
    service.retry(&retry_task.id).unwrap();
    let observation = service.run(&retry_task.id).unwrap();
    assert_eq!(observation.status.as_str(), "extracted");
    assert_eq!(observation.provider, "fake-provider");
    assert_eq!(
        service.get_task(&retry_task.id).unwrap().status.as_str(),
        "completed"
    );
    assert_eq!(observations.list_regions(&observation.id).unwrap().len(), 1);

    // No-key embedding provider degrades explicitly, never silently succeeds.
    let no_key = AnalysisService::new(
        ws.store(),
        NoEmbeddingProvider,
        Box::new(FixedClock(Utc::now())),
        RetryPolicy::new(100, 1, 0),
    );
    let embed = no_key
        .submit(AnalysisSubmission::new(
            project.id.as_str(),
            "screen-1",
            EntityKind::Screen,
            AnalysisCapability::Embedding,
            "key-embed",
            "local://image-1",
            "asset-1",
            policy_id,
        ))
        .unwrap();
    let err = no_key.run(&embed.id).unwrap_err();
    assert!(matches!(err, AppError::Provider(_)));
    assert_eq!(
        no_key.get_task(&embed.id).unwrap().status.as_str(),
        "failed"
    );
    assert_eq!(
        no_key.get_task(&embed.id).unwrap().error.as_deref(),
        Some("PROVIDER_NOT_CONFIGURED")
    );
}

#[test]
fn phase3_observation_regions_and_human_verification() {
    let ws = workspace();
    let service = ObservationService::new(ws.store(), Box::new(FixedClock(Utc::now())));
    let observation = service
        .record_observation(
            "screen-2",
            EntityKind::Screen,
            "fake-vision",
            "model-a",
            "asset-2",
            serde_json::json!({"title": "Sign in", "tags": ["auth"]}),
            0.7,
        )
        .unwrap();
    assert_eq!(observation.status.as_str(), "extracted");

    let size = ImageSize::new(800, 600).unwrap();
    let space = CoordinateSpace::ImagePixels;
    let bbox = |x: f64| BoundingBox::new(x, x, 100.0, 50.0, space, size).unwrap();
    let parent = service
        .add_region(&observation.id, None, bbox(0.0), "card", 0.7)
        .unwrap();
    let child = service
        .add_region(
            &observation.id,
            Some(parent.id.clone()),
            bbox(10.0),
            "button",
            0.8,
        )
        .unwrap();
    assert_eq!(service.list_regions(&observation.id).unwrap().len(), 2);
    // A nonexistent parent is rejected before persistence.
    let bad_parent = service
        .add_region(
            &observation.id,
            Some("missing-parent".into()),
            bbox(20.0),
            "bad",
            0.5,
        )
        .unwrap_err();
    assert!(matches!(bad_parent, AppError::Validation(_)));
    assert_eq!(service.list_regions(&observation.id).unwrap().len(), 2);

    // Non-human actors cannot verification-bless the observation.
    let rejected_actor = service
        .verify(
            &observation.id,
            SubjectType::AgentHost,
            "agent-1",
            Some("not human".into()),
        )
        .unwrap_err();
    assert!(matches!(rejected_actor, AppError::Forbidden(_)));
    assert_eq!(
        service
            .get_observation(&observation.id)
            .unwrap()
            .status
            .as_str(),
        "extracted"
    );
    assert!(service
        .list_verification_events(&observation.id)
        .unwrap()
        .is_empty());
    let no_fact = service
        .record_verified_fact(&observation.id, "title", serde_json::json!("Sign in"), 1.0)
        .unwrap_err();
    assert!(matches!(no_fact, AppError::PolicyBlocked(_)));

    let first = service
        .verify(
            &observation.id,
            SubjectType::HumanUser,
            "designer-1",
            Some("confirmed".into()),
        )
        .unwrap();
    assert_eq!(
        service
            .get_observation(&observation.id)
            .unwrap()
            .status
            .as_str(),
        "verified"
    );
    let second = service
        .verify(
            &observation.id,
            SubjectType::HumanUser,
            "designer-2",
            Some("re-confirmed".into()),
        )
        .unwrap();
    let events = service.list_verification_events(&observation.id).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].id, first.id);
    assert_eq!(events[1].id, second.id);
    let fact = service
        .record_verified_fact(&observation.id, "title", serde_json::json!("Sign in"), 0.95)
        .unwrap();
    assert_eq!(fact.verified_event_id, second.id);
    assert_eq!(service.list_facts(&observation.id).unwrap().len(), 1);

    // Rejecting later is recorded as another append-only event and blocks new facts.
    service
        .reject(
            &observation.id,
            SubjectType::HumanUser,
            "designer-1",
            Some("wrong".into()),
        )
        .unwrap();
    assert_eq!(
        service
            .get_observation(&observation.id)
            .unwrap()
            .status
            .as_str(),
        "rejected"
    );
    assert_eq!(
        service
            .list_verification_events(&observation.id)
            .unwrap()
            .len(),
        3
    );
    let fact_after_reject = service
        .record_verified_fact(&observation.id, "other", serde_json::json!("x"), 0.5)
        .unwrap_err();
    assert!(matches!(fact_after_reject, AppError::PolicyBlocked(_)));
    let detail = service.detail(&observation.id).unwrap();
    assert_eq!(detail.regions.len(), 2);
    assert_eq!(detail.events.len(), 3);
    assert_eq!(detail.facts.len(), 1);
    assert_eq!(child.observation_id, observation.id);
}

#[test]
fn phase3_research_run_resume_reference_lock_and_revocation() {
    let awake_clock = Box::new(FixedClock(Utc::now()));
    let ws = workspace();
    let project = ws.create_project("P3 Research").unwrap();
    let policy_id = "pol-p3-research";
    seed_policy(ws.store(), policy_id, all_flags());
    let now = Utc::now();
    let asset = AssetId::parse("asset-p3-evidence").unwrap();
    ws.store().insert_evidence("ev-1", &asset, now).unwrap();
    ws.store()
        .conn()
        .execute(
            "UPDATE evidence SET policy_snapshot_id=?1 WHERE id='ev-1'",
            [policy_id],
        )
        .unwrap();
    let board = ResearchBoardService::new(ws.store(), awake_clock);

    let run = board
        .start_run(
            project.id.as_str(),
            serde_json::json!({"queries": ["checkout flow"]}),
        )
        .unwrap();
    assert_eq!(run.status.as_str(), "planned");
    let running = board.resume_run(&run.id).unwrap();
    assert_eq!(running.status.as_str(), "running");
    let result = board
        .append_result(
            &run.id,
            EntityKind::Screen,
            "screen-run-1",
            "Checkout study",
            vec!["ev-1".into()],
            0.8,
            serde_json::json!({"coverage": 0.8}),
            serde_json::json!({"summary": "found checkout pattern"}),
        )
        .unwrap();
    let paused = board.pause_run(&run.id).unwrap();
    assert_eq!(paused.status.as_str(), "paused");
    let resumed = board.resume_run(&run.id).unwrap();
    assert_eq!(resumed.status.as_str(), "running");
    let completed = board.complete_run(&run.id, "# Research report").unwrap();
    assert_eq!(completed.status.as_str(), "completed");
    assert_eq!(
        board.get_run(&run.id).unwrap().report_markdown.as_deref(),
        Some("# Research report")
    );
    let stored_results = board.list_results(&run.id).unwrap();
    assert_eq!(stored_results.len(), 1);
    assert_eq!(stored_results[0].id, result.id);
    assert_eq!(stored_results[0].run_id, result.run_id);
    assert_eq!(stored_results[0].title, result.title);
    assert_eq!(stored_results[0].evidence_ids, result.evidence_ids);
    assert_eq!(stored_results[0].confidence, result.confidence);
    assert_eq!(stored_results[0].payload, result.payload);
    assert_eq!(board.list_runs(project.id.as_str()).unwrap().len(), 1);

    // Reference lock requires active policy and existing evidence.
    let lock_request = |evidence: Vec<String>| ReferenceLockRequest {
        project_id: project.id.to_string(),
        entity_type: EntityKind::Screen,
        entity_id: "screen-run-1".into(),
        purpose: "design recommendation".into(),
        policy_snapshot_id: policy_id.into(),
        evidence_ids: evidence,
        locked_by: "designer-1".into(),
    };
    assert!(matches!(
        board.lock_reference(lock_request(vec![])).unwrap_err(),
        AppError::Validation(_)
    ));
    assert!(matches!(
        board
            .lock_reference(lock_request(vec!["missing-evidence".into()]))
            .unwrap_err(),
        AppError::PolicyBlocked(_)
    ));
    let lock = board
        .lock_reference(lock_request(vec!["ev-1".into()]))
        .unwrap();
    assert_eq!(lock.evidence_ids, vec!["ev-1".to_string()]);
    let exported = board.export_reference(&lock.id).unwrap();
    assert_eq!(exported.lock.id, lock.id);
    assert_eq!(
        board
            .list_reference_locks(project.id.as_str())
            .unwrap()
            .len(),
        1
    );

    // Revocation blocks new locks and existing exports.
    revoke_policy(ws.store(), policy_id);
    assert!(matches!(
        board
            .lock_reference(lock_request(vec!["ev-1".into()]))
            .unwrap_err(),
        AppError::PolicyBlocked(_)
    ));
    assert!(matches!(
        board.export_reference(&lock.id).unwrap_err(),
        AppError::PolicyBlocked(_)
    ));
}

#[test]
fn phase3_unified_retrieval_cursor_rights_embedding_rebuild() {
    let now = Utc::now();
    let ws = workspace();
    let project = ws.create_project("P3 Retrieval").unwrap();
    let policy_id = "pol-p3-retrieval";
    seed_policy(ws.store(), policy_id, all_flags());
    let observation_service = ObservationService::new(ws.store(), Box::new(FixedClock(now)));
    let obs = observation_service
        .record_observation(
            "screen-r1",
            EntityKind::Screen,
            "vision",
            "model",
            "asset-r1",
            serde_json::json!({
                "title": "Checkout mobile screen",
                "body": "Primary checkout action and payment summary",
                "tags": ["checkout", "mobile"]
            }),
            0.9,
        )
        .unwrap();
    index_observation(ws.store(), project.id.as_str(), &obs, policy_id).unwrap();
    let evidence_asset = AssetId::parse("asset-p3-research-evidence").unwrap();
    ws.store()
        .insert_evidence("ev-1", &evidence_asset, now)
        .unwrap();
    ws.store()
        .conn()
        .execute(
            "UPDATE evidence SET policy_snapshot_id=?1 WHERE id='ev-1'",
            [policy_id],
        )
        .unwrap();
    let board = ResearchBoardService::new(ws.store(), Box::new(FixedClock(now)));
    let run = board
        .start_run(project.id.as_str(), serde_json::json!({"q": "checkout"}))
        .unwrap();
    let result = board
        .append_result(
            &run.id,
            EntityKind::Screen,
            "screen-r2",
            "Checkout research result",
            vec!["ev-1".into()],
            0.8,
            serde_json::json!({"match": "checkout"}),
            serde_json::json!({"summary": "checkout benchmark"}),
        )
        .unwrap();
    index_research_result(ws.store(), project.id.as_str(), &result, policy_id).unwrap();
    let library = LibraryRecord {
        entity_type: "screen".into(),
        entity_id: "library-r3".into(),
        title: "Library checkout screen".into(),
        body: "A checkout reference from Phase 2 library".into(),
        tags: vec!["checkout".into()],
        provenance: serde_json::json!({"project_id": project.id.as_str()}),
        rights_state: "user_owned".into(),
        can_index_text: true,
        confidence: 0.7,
        policy_snapshot_id: None,
        updated_at: now,
    };
    upsert_document(ws.store(), &library).unwrap();

    let req = SearchRequest {
        project_id: Some(project.id.to_string()),
        text: Some("checkout".into()),
        limit: 2,
        ..Default::default()
    };
    let page = search(ws.store(), &req, now).unwrap();
    assert_eq!(page.mode, SearchMode::Lexical);
    assert!(page.degraded_reason.is_none());
    assert_eq!(page.items.len(), 2);
    assert!(page.next_cursor.is_some());
    assert!(page
        .items
        .iter()
        .all(|h| h.explanation.contains("lexical") || h.explanation.contains("matched")));
    let first_ids: Vec<(String, String)> = page
        .items
        .iter()
        .map(|h| (h.entity_type.clone(), h.entity_id.clone()))
        .collect();
    let mut all = first_ids.clone();
    let mut cursor = page.next_cursor.clone();
    while let Some(c) = cursor {
        let next_req = SearchRequest {
            cursor: Some(c),
            ..req.clone()
        };
        let next = search(ws.store(), &next_req, now).unwrap();
        assert!(!next.items.is_empty());
        for hit in &next.items {
            let key = (hit.entity_type.clone(), hit.entity_id.clone());
            assert!(!all.contains(&key), "duplicate hit {key:?}");
            all.push(key);
        }
        cursor = next.next_cursor;
    }
    assert!(all
        .iter()
        .any(|(t, id)| t == "observation" && id == &obs.id));
    assert!(all
        .iter()
        .any(|(t, id)| t == "research_result" && id == &result.id));
    assert!(all
        .iter()
        .any(|(t, id)| t == "screen" && id == "library-r3"));
    assert_eq!(all.len(), 3);

    let filtered = search(
        ws.store(),
        &SearchRequest {
            project_id: Some(project.id.to_string()),
            text: Some("checkout".into()),
            entity_types: vec!["observation".into()],
            limit: 10,
            ..Default::default()
        },
        now,
    )
    .unwrap();
    assert_eq!(filtered.items.len(), 1);
    assert_eq!(filtered.items[0].entity_id, obs.id);
    let tagged = search(
        ws.store(),
        &SearchRequest {
            text: Some("checkout".into()),
            tag: Some("mobile".into()),
            limit: 10,
            ..Default::default()
        },
        now,
    )
    .unwrap();
    assert_eq!(tagged.items.len(), 1);
    assert_eq!(tagged.items[0].entity_id, obs.id);
    assert!(matches!(
        search(
            ws.store(),
            &SearchRequest {
                cursor: Some("not-a-cursor".into()),
                ..req.clone()
            },
            now
        )
        .unwrap_err(),
        AppError::Validation(_)
    ));
    let other_req = SearchRequest {
        text: Some("different".into()),
        cursor: page.next_cursor.clone(),
        ..req.clone()
    };
    assert!(matches!(
        search(ws.store(), &other_req, now).unwrap_err(),
        AppError::Validation(_)
    ));

    // No stored embedding: explicit lexical fallback with explanation.
    let query_vec = deterministic_embedding("checkout mobile screen");
    let degraded = search(
        ws.store(),
        &SearchRequest {
            text: Some("checkout".into()),
            embedding: Some(query_vec.clone()),
            limit: 10,
            ..Default::default()
        },
        now,
    )
    .unwrap();
    assert_eq!(degraded.mode, SearchMode::Lexical);
    assert!(degraded.degraded_reason.is_some());
    assert!(degraded.items.iter().any(|h| h.entity_id == obs.id));

    // Add an embedding for the observation; search uses hybrid fusion.
    ws.store()
        .conn()
        .execute(
            "INSERT INTO retrieval_embeddings(id, document_id, model, vector_json, dim, created_at)
             VALUES ('emb-1', ?1, 'test', ?2, ?3, ?4)",
            rusqlite::params![
                format!("obs:{}", obs.id),
                serde_json::to_string(&deterministic_embedding("checkout mobile screen")).unwrap(),
                deterministic_embedding("checkout mobile screen").len() as i64,
                now.to_rfc3339()
            ],
        )
        .unwrap();
    let hybrid = search(
        ws.store(),
        &SearchRequest {
            text: Some("checkout".into()),
            embedding: Some(query_vec),
            limit: 10,
            ..Default::default()
        },
        now,
    )
    .unwrap();
    assert_eq!(hybrid.mode, SearchMode::Hybrid);
    let obs_hit = hybrid.items.iter().find(|h| h.entity_id == obs.id).unwrap();
    assert!(obs_hit.semantic_score.is_some());
    assert!(obs_hit.explanation.contains("embedding"));
    assert!(obs_hit.limitations.iter().any(|l| l == "no_evidence_links"));

    // A document whose policy forbids embedding never receives a semantic score.
    let mut no_embed_flags = all_flags();
    no_embed_flags.can_embed = false;
    let no_embed_policy = "pol-no-embed";
    seed_policy(ws.store(), no_embed_policy, no_embed_flags);
    let no_embed_obs = observation_service
        .record_observation(
            "screen-noembed",
            EntityKind::Screen,
            "fake-vision",
            "model-a",
            "asset-noembed",
            serde_json::json!({"title": "Checkout no embed", "body": "checkout mobile"}),
            0.7,
        )
        .unwrap();
    index_observation(
        ws.store(),
        project.id.as_str(),
        &no_embed_obs,
        no_embed_policy,
    )
    .unwrap();
    ws.store()
        .conn()
        .execute(
            "INSERT INTO retrieval_embeddings(id, document_id, model, vector_json, dim, created_at)
             VALUES ('emb-noembed', ?1, 'test', ?2, ?3, ?4)",
            rusqlite::params![
                format!("obs:{}", no_embed_obs.id),
                serde_json::to_string(&deterministic_embedding("checkout mobile screen")).unwrap(),
                deterministic_embedding("checkout mobile screen").len() as i64,
                now.to_rfc3339()
            ],
        )
        .unwrap();
    let hybrid_denied = search(
        ws.store(),
        &SearchRequest {
            text: Some("checkout".into()),
            embedding: Some(deterministic_embedding("checkout mobile screen")),
            limit: 10,
            ..Default::default()
        },
        now,
    )
    .unwrap();
    let denied_hit = hybrid_denied
        .items
        .iter()
        .find(|h| h.entity_id == no_embed_obs.id)
        .unwrap();
    assert!(denied_hit.semantic_score.is_none());
    assert!(denied_hit
        .limitations
        .iter()
        .any(|l| l == "embedding_not_permitted"));

    // Rebuild is repeatable and does not duplicate; revocation removes rights-blocked rows.
    let count = rebuild_index(ws.store(), now).unwrap();
    assert_eq!(count, 3);
    assert_eq!(rebuild_index(ws.store(), now).unwrap(), 3);
    let after_rebuild = search(
        ws.store(),
        &SearchRequest {
            text: Some("checkout".into()),
            limit: 10,
            ..Default::default()
        },
        now,
    )
    .unwrap();
    let obs_count = after_rebuild
        .items
        .iter()
        .filter(|h| h.entity_id == obs.id)
        .count();
    assert_eq!(obs_count, 1);

    revoke_policy(ws.store(), policy_id);
    assert_eq!(rebuild_index(ws.store(), now).unwrap(), 1);
    let revoked = search(
        ws.store(),
        &SearchRequest {
            text: Some("checkout".into()),
            limit: 10,
            ..Default::default()
        },
        now,
    )
    .unwrap();
    assert!(revoked.items.iter().all(|h| h.entity_id != obs.id));
    assert!(revoked.items.iter().all(|h| h.entity_id != result.id));

    // Rights filter cannot surface revoked data either.
    let revoked_filter = search(
        ws.store(),
        &SearchRequest {
            text: Some("checkout".into()),
            rights_states: vec!["revoked".into()],
            limit: 10,
            ..Default::default()
        },
        now,
    )
    .unwrap();
    assert!(revoked_filter.items.is_empty());
}

#[test]
fn phase3_domain_validation_and_coordinate_roundtrip() {
    let size = ImageSize::new(800, 600).unwrap();
    let pixels = BoundingBox::from_pixels(80.0, 60.0, 200.0, 120.0, size).unwrap();
    let normalized = pixels.to_normalized().unwrap();
    assert_eq!(normalized.space, CoordinateSpace::Normalized);
    assert_eq!(normalized.image_size, size);
    let back = normalized.to_pixels().unwrap();
    assert!((back.x - pixels.x).abs() < 1e-6);
    assert!((back.y - pixels.y).abs() < 1e-6);
    assert!((back.width - pixels.width).abs() < 1e-6);
    assert!((back.height - pixels.height).abs() < 1e-6);

    let ws = workspace();
    let service = ObservationService::new(ws.store(), Box::new(SystemClock));
    assert!(service
        .record_observation(
            "screen-nan",
            EntityKind::Screen,
            "provider",
            "model",
            "asset-nan",
            serde_json::json!({}),
            f64::NAN
        )
        .is_err());

    let now = Utc::now();
    let bbox = BoundingBox::from_pixels(0.0, 0.0, 10.0, 10.0, size).unwrap();
    let a = Region::new("r-a", "obs-1", Some("r-b".into()), bbox, "a", 0.5, now).unwrap();
    let b = Region::new("r-b", "obs-1", Some("r-a".into()), bbox, "b", 0.5, now).unwrap();
    assert!(validate_region_tree("obs-1", &[a, b], 4).is_err());

    let d1 = Region::new("d-1", "obs-1", None, bbox, "d1", 0.5, now).unwrap();
    let d2 = Region::new("d-2", "obs-1", Some("d-1".into()), bbox, "d2", 0.5, now).unwrap();
    let d3 = Region::new("d-3", "obs-1", Some("d-2".into()), bbox, "d3", 0.5, now).unwrap();
    let chain = vec![d1, d2, d3];
    assert!(validate_region_tree("obs-1", &chain, 2).is_err());
    assert!(validate_region_tree("obs-1", &chain, 3).is_ok());
}

#[test]
fn phase3_research_compare_evidence_gaps_and_persistence() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("research.db");
    let migrations = migrations_dir();
    let (run_id, result_a_id, result_b_id) = {
        let ws = Workspace::open(&db, &migrations).unwrap();
        let project = ws.create_project("P3 Compare").unwrap();
        let board = ResearchBoardService::new(ws.store(), Box::new(SystemClock));
        let run = board
            .start_run(
                project.id.as_str(),
                serde_json::json!({"queries": ["compare"]}),
            )
            .unwrap();
        board.resume_run(&run.id).unwrap();
        let a = board
            .append_result(
                &run.id,
                EntityKind::Screen,
                "case-a",
                "Case A",
                vec![],
                0.8,
                serde_json::json!({"score": 0.8}),
                serde_json::json!({"layout": "grid", "cta": "blue"}),
            )
            .unwrap();
        let b = board
            .append_result(
                &run.id,
                EntityKind::Screen,
                "case-b",
                "Case B",
                vec![],
                0.7,
                serde_json::json!({"score": 0.7}),
                serde_json::json!({"layout": "list", "cta": "blue"}),
            )
            .unwrap();
        let comparison = board
            .compare_cases(&run.id, &[a.id.clone(), b.id.clone()])
            .unwrap();
        assert_eq!(
            comparison.common.get("cta"),
            Some(&serde_json::json!("blue"))
        );
        assert!(comparison.differences.contains_key("layout"));
        assert!(comparison
            .evidence_gaps
            .iter()
            .any(|g| g.reason == "no_evidence"));
        board.complete_run(&run.id, "done").unwrap();
        (run.id.clone(), a.id, b.id)
    };
    assert!(!result_a_id.is_empty() && !result_b_id.is_empty());

    // Board, comparison inputs and results survive reopening the persisted database.
    let ws = Workspace::open(&db, &migrations).unwrap();
    let board = ResearchBoardService::new(ws.store(), Box::new(SystemClock));
    assert_eq!(board.get_run(&run_id).unwrap().status.as_str(), "completed");
    let results = board.list_results(&run_id).unwrap();
    assert_eq!(results.len(), 2);
    let comparison = board
        .compare_cases(&run_id, &[result_a_id, result_b_id.clone()])
        .unwrap();
    assert!(comparison.common.contains_key("cta"));
    assert!(comparison
        .evidence_gaps
        .iter()
        .any(|g| g.case_id == result_b_id));
}

#[test]
fn denied_retrieval_document_clears_text_and_embeddings() {
    let now = Utc::now();
    let ws = workspace();
    let project = ws.create_project("P3 Retention").unwrap();
    let allowed_policy = "pol-retain-allowed";
    seed_policy(ws.store(), allowed_policy, all_flags());
    let observation_service = ObservationService::new(ws.store(), Box::new(FixedClock(now)));
    let obs = observation_service
        .record_observation(
            "screen-retain",
            EntityKind::Screen,
            "vision",
            "model",
            "asset-retain",
            serde_json::json!({
                "title": "Secret checkout title",
                "body": "sensitive checkout body",
                "tags": ["private"]
            }),
            0.9,
        )
        .unwrap();
    index_observation(ws.store(), project.id.as_str(), &obs, allowed_policy).unwrap();
    let doc_id = format!("obs:{}", obs.id);
    ws.store()
        .conn()
        .execute(
            "INSERT INTO retrieval_embeddings(id, document_id, model, vector_json, dim, created_at)
             VALUES ('emb-retain', ?1, 'test', '[0.1,0.2]', 2, ?2)",
            rusqlite::params![doc_id, now.to_rfc3339()],
        )
        .unwrap();

    let mut denied_flags = all_flags();
    denied_flags.can_index_text = false;
    denied_flags.can_embed = false;
    let denied_policy = "pol-retain-denied";
    seed_policy(ws.store(), denied_policy, denied_flags);
    index_observation(ws.store(), project.id.as_str(), &obs, denied_policy).unwrap();

    let conn = ws.store().conn();
    let (title, body, tags, provenance, evidence, can_index, can_embed): (
        String,
        String,
        String,
        String,
        String,
        i64,
        i64,
    ) = conn
        .query_row(
            "SELECT title, body, tags_json, provenance_json, evidence_json,
                    can_index_text, can_embed
             FROM retrieval_documents WHERE id=?1",
            [&doc_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(title, "");
    assert_eq!(body, "");
    assert_eq!(tags, "[]");
    assert_eq!(provenance, "{}");
    assert_eq!(evidence, "[]");
    assert_eq!((can_index, can_embed), (0, 0));
    let fts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM retrieval_fts WHERE document_id=?1",
            [&doc_id],
            |row| row.get(0),
        )
        .unwrap();
    let embeddings: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM retrieval_embeddings WHERE document_id=?1",
            [&doc_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!((fts, embeddings), (0, 0));
}

#[test]
fn research_domain_validation_rejects_duplicates_unknown_cases_and_bad_evidence() {
    let now = Utc::now();
    let ws = workspace();
    let project = ws.create_project("P3 Research Validation").unwrap();
    let policy_id = "pol-p3-validate";
    seed_policy(ws.store(), policy_id, all_flags());
    let board = ResearchBoardService::new(ws.store(), Box::new(FixedClock(now)));
    let run = board
        .start_run(project.id.as_str(), serde_json::json!({"q": "validate"}))
        .unwrap();

    assert!(matches!(
        board
            .append_result(
                &run.id,
                EntityKind::Screen,
                "screen-bad-payload",
                "Bad payload",
                vec![],
                0.5,
                serde_json::json!({}),
                serde_json::json!(["not", "an", "object"]),
            )
            .unwrap_err(),
        AppError::Validation(_)
    ));
    assert!(matches!(
        board
            .append_result(
                &run.id,
                EntityKind::Screen,
                "screen-missing-ev",
                "Missing evidence",
                vec!["ev-missing".into()],
                0.5,
                serde_json::json!({}),
                serde_json::json!({"x": 1}),
            )
            .unwrap_err(),
        AppError::PolicyBlocked(_)
    ));

    let asset = AssetId::parse("asset-p3-validate").unwrap();
    ws.store().insert_evidence("ev-valid", &asset, now).unwrap();
    ws.store()
        .conn()
        .execute(
            "UPDATE evidence SET policy_snapshot_id=?1 WHERE id='ev-valid'",
            [policy_id],
        )
        .unwrap();
    let a = board
        .append_result(
            &run.id,
            EntityKind::Screen,
            "screen-a",
            "A",
            vec!["ev-valid".into()],
            0.8,
            serde_json::json!({}),
            serde_json::json!({"layout": "grid"}),
        )
        .unwrap();
    assert!(matches!(
        board
            .append_result(
                &run.id,
                EntityKind::Screen,
                "screen-a",
                "Duplicate A",
                vec![],
                0.8,
                serde_json::json!({}),
                serde_json::json!({"layout": "grid"}),
            )
            .unwrap_err(),
        AppError::Conflict(_)
    ));
    let b = board
        .append_result(
            &run.id,
            EntityKind::Screen,
            "screen-b",
            "B",
            vec![],
            0.7,
            serde_json::json!({}),
            serde_json::json!({"layout": "list"}),
        )
        .unwrap();
    let c = board
        .append_result(
            &run.id,
            EntityKind::App,
            "app-c",
            "C",
            vec![],
            0.6,
            serde_json::json!({}),
            serde_json::json!({"layout": "list"}),
        )
        .unwrap();
    assert!(matches!(
        board
            .compare_cases(&run.id, &[a.id.clone(), "unknown".into()])
            .unwrap_err(),
        AppError::Validation(_)
    ));
    assert!(matches!(
        board
            .compare_cases(&run.id, &[a.id.clone(), a.id.clone()])
            .unwrap_err(),
        AppError::Validation(_)
    ));
    assert!(matches!(
        board
            .compare_cases(&run.id, &[a.id.clone(), c.id.clone()])
            .unwrap_err(),
        AppError::Validation(_)
    ));
    board.compare_cases(&run.id, &[a.id, b.id]).unwrap();
}

#[test]
fn search_snippet_is_unicode_safe_and_cursor_binds_embedding_values() {
    let ws = workspace();
    let now = Utc::now();
    let unicode_body = format!("checkout {}", "界".repeat(300));
    for (id, body) in [
        ("unicode-1", unicode_body),
        ("unicode-2", "checkout second".into()),
    ] {
        upsert_document(
            ws.store(),
            &LibraryRecord {
                entity_type: "screen".into(),
                entity_id: id.into(),
                title: "Unicode checkout".into(),
                body,
                tags: vec!["checkout".into()],
                provenance: serde_json::json!({}),
                rights_state: "user_owned".into(),
                can_index_text: true,
                confidence: 0.7,
                policy_snapshot_id: None,
                updated_at: now,
            },
        )
        .unwrap();
    }
    let req = SearchRequest {
        text: Some("checkout".into()),
        embedding: Some(vec![1.0, 0.0]),
        limit: 1,
        ..Default::default()
    };
    let page = search(ws.store(), &req, now).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].snippet.chars().count(), 240);
    let cursor = page.next_cursor.unwrap();
    let changed = SearchRequest {
        cursor: Some(cursor),
        embedding: Some(vec![0.0, 1.0]),
        ..req
    };
    assert!(matches!(
        search(ws.store(), &changed, now).unwrap_err(),
        AppError::Validation(_)
    ));
}
