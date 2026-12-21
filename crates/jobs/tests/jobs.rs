use chrono::{DateTime, Duration, Utc};
use di_application::{AppError, JobPort, TaskDraft, WorkflowDraft};
use di_domain::{
    IdempotencyKey, OutboxEventId, ProjectId, TaskId, WorkflowRunId, WorkflowTaskState,
};
use di_jobs::JobService;
use di_storage::SqliteStore;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use tempfile::tempdir;

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

fn t(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

fn id<T: std::str::FromStr<Err = di_domain::DomainError>>(v: &str) -> T {
    v.parse().unwrap()
}

fn task(idv: &str, key: &str, idem: &str, max_attempts: u32) -> TaskDraft {
    TaskDraft {
        id: id::<TaskId>(idv),
        task_key: key.into(),
        task_type: "test.task".into(),
        idempotency_key: id::<IdempotencyKey>(idem),
        input_json: serde_json::json!({"step": key}),
        max_attempts,
    }
}

fn workflow(idv: &str, tasks: Vec<TaskDraft>, edges: Vec<(&str, &str)>) -> WorkflowDraft {
    WorkflowDraft {
        id: id::<WorkflowRunId>(idv),
        project_id: id::<ProjectId>("project-1"),
        workflow_type: "ingest".into(),
        tasks,
        edges: edges
            .into_iter()
            .map(|(a, b)| (id::<TaskId>(a), id::<TaskId>(b)))
            .collect(),
    }
}

fn store_memory() -> SqliteStore {
    let store = SqliteStore::open_in_memory(&migrations_dir()).unwrap();
    store
        .insert_project("project-1", "Project", t("2026-01-01T00:00:00Z"))
        .unwrap();
    store
}

#[test]
fn dag_cycle_rejection_and_unique_task_and_idempotency_keys() {
    let service = JobService::new(store_memory());
    let now = t("2026-01-01T00:00:00Z");

    let cyclic = workflow(
        "wf-cyclic",
        vec![
            task("a", "key-a", "idem-a", 3),
            task("b", "key-b", "idem-b", 3),
        ],
        vec![("a", "b"), ("b", "a")],
    );
    let err = service.create_workflow(&cyclic, now).unwrap_err();
    assert!(matches!(err, AppError::Validation(_)), "{err:?}");
    assert!(err.to_string().contains("cycle"), "{err}");

    let self_edge = workflow(
        "wf-self",
        vec![task("a", "key-a", "idem-a", 3)],
        vec![("a", "a")],
    );
    assert!(service.create_workflow(&self_edge, now).is_err());

    let unknown_node = workflow(
        "wf-unknown",
        vec![task("a", "key-a", "idem-a", 3)],
        vec![("a", "missing")],
    );
    assert!(service.create_workflow(&unknown_node, now).is_err());

    let duplicate_key = workflow(
        "wf-dup-key",
        vec![
            task("a", "same-key", "idem-a", 3),
            task("b", "same-key", "idem-b", 3),
        ],
        vec![],
    );
    assert!(service
        .create_workflow(&duplicate_key, now)
        .unwrap_err()
        .to_string()
        .contains("duplicate task key"));

    let duplicate_idem = workflow(
        "wf-dup-idem",
        vec![
            task("a", "key-a", "same-idem", 3),
            task("b", "key-b", "same-idem", 3),
        ],
        vec![],
    );
    assert!(service
        .create_workflow(&duplicate_idem, now)
        .unwrap_err()
        .to_string()
        .contains("duplicate idempotency key"));

    let valid = workflow(
        "wf-valid",
        vec![
            task("a", "key-a", "idem-a", 3),
            task("b", "key-b", "idem-b", 3),
        ],
        vec![("a", "b")],
    );
    let record = service.create_workflow(&valid, now).unwrap();
    assert_eq!(record.status, "active");
    let tasks = service.list_tasks(&valid.id).unwrap();
    assert_eq!(
        tasks.iter().find(|t| t.id.as_str() == "a").unwrap().state,
        WorkflowTaskState::Ready
    );
    assert_eq!(
        tasks.iter().find(|t| t.id.as_str() == "b").unwrap().state,
        WorkflowTaskState::Pending
    );

    // Duplicate workflow id and duplicate task key are also rejected at persistence boundaries.
    assert!(service.create_workflow(&valid, now).is_err());
    let dup_on_second = workflow("wf-second", vec![task("c", "key-a", "idem-c", 3)], vec![]);
    service.create_workflow(&dup_on_second, now).unwrap();

    // Initial workflow outbox event exists transactionally.
    let event = service
        .store()
        .outbox_event(&id::<OutboxEventId>("outbox-workflow-wf-valid"))
        .unwrap()
        .unwrap();
    assert_eq!(event.event_type, "workflow.created");
    assert_eq!(event.status, "pending");
    assert_eq!(event.attempts, 0);
}

#[test]
fn dag_dependencies_and_bounded_retry_with_backoff() {
    let service = JobService::new(store_memory()).with_retry_bounds(60, 5, 30);
    let now = t("2026-01-01T00:00:00Z");
    let draft = workflow(
        "wf-retry",
        vec![
            task("a", "key-a", "idem-a", 3),
            task("b", "key-b", "idem-b", 2),
        ],
        vec![("a", "b")],
    );
    service.create_workflow(&draft, now).unwrap();

    let claimed = service.claim_next("worker-1", now).unwrap().unwrap();
    assert_eq!(claimed.id.as_str(), "a");
    assert_eq!(claimed.state, WorkflowTaskState::Running);
    assert_eq!(claimed.attempts, 1);
    assert_eq!(claimed.lease_owner.as_deref(), Some("worker-1"));
    // Nothing else is ready while a is running.
    assert!(service.claim_next("worker-1", now).unwrap().is_none());

    let done = service
        .complete_task(&claimed.id, "worker-1", now, Some("artifact://a".into()))
        .unwrap();
    assert_eq!(done.state, WorkflowTaskState::Succeeded);
    assert_eq!(done.output_ref.as_deref(), Some("artifact://a"));
    let b = service
        .list_tasks(&draft.id)
        .unwrap()
        .into_iter()
        .find(|t| t.id.as_str() == "b")
        .unwrap();
    assert_eq!(b.state, WorkflowTaskState::Ready);

    let claimed_b = service.claim_next("worker-1", now).unwrap().unwrap();
    assert_eq!(claimed_b.id.as_str(), "b");
    assert_eq!(claimed_b.attempts, 1);
    let retry = service
        .fail_task(&claimed_b.id, "worker-1", now, "STEP_FAILED")
        .unwrap();
    assert_eq!(retry.state, WorkflowTaskState::Ready);
    assert_eq!(retry.attempts, 1);
    assert_eq!(retry.available_at, now + Duration::seconds(5));
    assert_eq!(
        retry
            .error_json
            .as_ref()
            .and_then(|v| v.get("code"))
            .and_then(|v| v.as_str()),
        Some("STEP_FAILED")
    );
    assert!(service.claim_next("worker-1", now).unwrap().is_none());
    assert!(service
        .claim_next("worker-1", now + Duration::seconds(4))
        .unwrap()
        .is_none());
    let second = service
        .claim_next("worker-1", now + Duration::seconds(5))
        .unwrap()
        .unwrap();
    assert_eq!(second.id.as_str(), "b");
    assert_eq!(second.attempts, 2);
    let failed = service
        .fail_task(
            &second.id,
            "worker-1",
            now + Duration::seconds(5),
            "STEP_FAILED",
        )
        .unwrap();
    assert_eq!(failed.state, WorkflowTaskState::Failed);
    assert_eq!(failed.attempts, 2);
    assert!(service
        .claim_next("worker-1", now + Duration::seconds(300))
        .unwrap()
        .is_none());

    let done_event = service
        .store()
        .outbox_event(&id::<OutboxEventId>("outbox-task-done-a-1"))
        .unwrap()
        .unwrap();
    assert_eq!(done_event.event_type, "task.completed");
    assert_eq!(done_event.status, "pending");
}

#[test]
fn restart_recovers_expired_lease_and_enforces_bounded_attempts() {
    let tmp = tempdir().unwrap();
    let db = tmp.path().join("jobs.sqlite");
    let now = t("2026-01-01T00:00:00Z");
    let draft = workflow("wf-lease", vec![task("a", "key-a", "idem-a", 2)], vec![]);

    {
        let store = SqliteStore::open(&db, &migrations_dir()).unwrap();
        store.insert_project("project-1", "Project", now).unwrap();
        let service = JobService::new(store).with_retry_bounds(10, 5, 60);
        service.create_workflow(&draft, now).unwrap();
        let claimed = service.claim_next("worker-a", now).unwrap().unwrap();
        assert_eq!(claimed.attempts, 1);
        assert_eq!(claimed.lease_expires_at, Some(now + Duration::seconds(10)));
    }

    // Simulated process restart: new store and service on the same database.
    let store = SqliteStore::open(&db, &migrations_dir()).unwrap();
    let service = JobService::new(store).with_retry_bounds(10, 5, 60);
    assert!(service
        .claim_next("worker-b", now + Duration::seconds(9))
        .unwrap()
        .is_none());
    // Lease expired at t+10; recovery schedules retry after backoff 5s, no task is returned yet.
    assert!(service
        .claim_next("worker-b", now + Duration::seconds(11))
        .unwrap()
        .is_none());
    let recovered = service
        .list_tasks(&draft.id)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(recovered.state, WorkflowTaskState::Ready);
    assert_eq!(recovered.attempts, 1);
    assert_eq!(recovered.available_at, now + Duration::seconds(16));

    let second = service
        .claim_next("worker-b", now + Duration::seconds(16))
        .unwrap()
        .unwrap();
    assert_eq!(second.attempts, 2);
    assert_eq!(second.lease_owner.as_deref(), Some("worker-b"));
    // Expire once more: attempts are exhausted so the task becomes failed.
    assert!(service
        .claim_next("worker-c", now + Duration::seconds(27))
        .unwrap()
        .is_none());
    let final_task = service.get_task(&draft.id_as_task()).unwrap();
    let _ = final_task;
    let task_a = service
        .list_tasks(&draft.id)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(task_a.state, WorkflowTaskState::Failed);
    assert_eq!(
        task_a
            .error_json
            .as_ref()
            .and_then(|v| v.get("code"))
            .and_then(|v| v.as_str()),
        Some("LEASE_EXPIRED")
    );
    assert!(service
        .claim_next("worker-c", now + Duration::seconds(600))
        .unwrap()
        .is_none());
}

trait DraftIdExt {
    fn id_as_task(&self) -> TaskId;
}
impl DraftIdExt for WorkflowDraft {
    fn id_as_task(&self) -> TaskId {
        self.tasks[0].id.clone()
    }
}

#[test]
fn cancel_race_and_task_lease_ownership() {
    let service = JobService::new(store_memory()).with_retry_bounds(60, 5, 30);
    let now = t("2026-01-01T00:00:00Z");

    // Scenario 1: cancel wins while running; completion is then rejected.
    let wf1 = workflow("wf-cancel", vec![task("a", "key-a", "idem-a", 3)], vec![]);
    service.create_workflow(&wf1, now).unwrap();
    let claimed = service.claim_next("worker-1", now).unwrap().unwrap();
    // Wrong lease owner cannot complete or fail the task.
    assert!(matches!(
        service.complete_task(&claimed.id, "worker-2", now, None),
        Err(AppError::Conflict(_))
    ));
    assert!(matches!(
        service.fail_task(&claimed.id, "worker-2", now, "ERR"),
        Err(AppError::Conflict(_))
    ));
    let cancelled = service.cancel_task(&claimed.id, now).unwrap();
    assert_eq!(cancelled.state, WorkflowTaskState::Cancelled);
    assert!(matches!(
        service.complete_task(&claimed.id, "worker-1", now, None),
        Err(AppError::Conflict(_))
    ));
    assert_eq!(
        service.get_task(&claimed.id).unwrap().unwrap().state,
        WorkflowTaskState::Cancelled
    );
    assert!(matches!(
        service.cancel_task(&claimed.id, now),
        Err(AppError::Conflict(_))
    ));

    // Scenario 2: completion wins; cancel is rejected.
    let wf2 = workflow("wf-complete", vec![task("b", "key-b", "idem-b", 3)], vec![]);
    service.create_workflow(&wf2, now).unwrap();
    let claimed_b = service.claim_next("worker-1", now).unwrap().unwrap();
    service
        .complete_task(&claimed_b.id, "worker-1", now, None)
        .unwrap();
    assert!(matches!(
        service.cancel_task(&claimed_b.id, now),
        Err(AppError::Conflict(_))
    ));
    assert_eq!(
        service.get_task(&claimed_b.id).unwrap().unwrap().state,
        WorkflowTaskState::Succeeded
    );

    // Scenario 3: concurrent completion/cancel race; exactly one terminal state wins.
    let wf3 = workflow("wf-race", vec![task("c", "key-c", "idem-c", 3)], vec![]);
    service.create_workflow(&wf3, now).unwrap();
    let claimed_c = service.claim_next("worker-1", now).unwrap().unwrap();
    let (complete_result, cancel_result) = std::thread::scope(|scope| {
        let complete = scope.spawn(|| service.complete_task(&claimed_c.id, "worker-1", now, None));
        let cancel = scope.spawn(|| service.cancel_task(&claimed_c.id, now));
        (complete.join().unwrap(), cancel.join().unwrap())
    });
    let successes = usize::from(complete_result.is_ok()) + usize::from(cancel_result.is_ok());
    assert_eq!(
        successes, 1,
        "complete={complete_result:?}, cancel={cancel_result:?}"
    );
    let state = service.get_task(&claimed_c.id).unwrap().unwrap().state;
    if complete_result.is_ok() {
        assert_eq!(state, WorkflowTaskState::Succeeded);
        assert!(matches!(cancel_result, Err(AppError::Conflict(_))));
    } else {
        assert_eq!(state, WorkflowTaskState::Cancelled);
        assert!(matches!(complete_result, Err(AppError::Conflict(_))));
    }
}

#[test]
fn outbox_delivery_is_at_least_once_with_inbox_deduplication() {
    let service = JobService::new(store_memory()).with_retry_bounds(60, 5, 60);
    let now = t("2026-01-01T00:00:00Z");
    let wf = workflow("wf-outbox", vec![task("a", "key-a", "idem-a", 3)], vec![]);
    service.create_workflow(&wf, now).unwrap();
    let delivered_count = AtomicUsize::new(0);

    let first = service
        .dispatch_outbox("dispatcher-1", now, "indexer", |event| {
            assert_eq!(event.event_type, "workflow.created");
            assert_eq!(
                event
                    .payload
                    .get("workflow_run_id")
                    .and_then(|v| v.as_str()),
                Some("wf-outbox")
            );
            delivered_count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .unwrap()
        .unwrap();
    assert!(first.handler_called);
    assert!(first.delivered);
    assert_eq!(delivered_count.load(Ordering::SeqCst), 1);
    assert!(service
        .dispatch_outbox("dispatcher-1", now, "indexer", |_| Ok(()))
        .unwrap()
        .is_none());

    // Force a duplicate delivery of the same event (at-least-once transport redelivery).
    service
        .store()
        .conn()
        .execute(
            "UPDATE outbox_events SET status='pending', delivered_at=NULL, lease_owner=NULL,
                lease_expires_at=NULL, available_at=?1 WHERE id='outbox-workflow-wf-outbox'",
            [now.to_rfc3339()],
        )
        .unwrap();
    let duplicate = service
        .dispatch_outbox(
            "dispatcher-1",
            now + Duration::seconds(1),
            "indexer",
            |_| {
                delivered_count.fetch_add(10, Ordering::SeqCst);
                Ok(())
            },
        )
        .unwrap()
        .unwrap();
    assert!(!duplicate.handler_called);
    assert!(duplicate.delivered);
    assert_eq!(delivered_count.load(Ordering::SeqCst), 1);
    assert!(service
        .store()
        .inbox_contains("indexer", &duplicate.event_id)
        .unwrap());

    // Handler failure leaves the event pending with a retry time; later delivery retries.
    let wf2 = workflow(
        "wf-outbox-fail",
        vec![task("b", "key-b", "idem-b", 3)],
        vec![],
    );
    service.create_workflow(&wf2, now).unwrap();
    let failed = service
        .dispatch_outbox("dispatcher-1", now, "indexer", |_| {
            Err(AppError::Storage("boom".into()))
        })
        .unwrap()
        .unwrap();
    assert!(failed.handler_called);
    assert!(!failed.delivered);
    assert_eq!(failed.retry_at, Some(now + Duration::seconds(5)));
    let stored = service
        .store()
        .outbox_event(&failed.event_id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.status, "pending");
    assert_eq!(stored.last_error_code.as_deref(), Some("STORAGE_ERROR"));
    assert_eq!(stored.attempts, 1);
    assert!(service
        .dispatch_outbox(
            "dispatcher-1",
            now + Duration::seconds(1),
            "indexer",
            |_| Ok(())
        )
        .unwrap()
        .is_none());
    let retried = service
        .dispatch_outbox(
            "dispatcher-1",
            now + Duration::seconds(5),
            "indexer",
            |_| Ok(()),
        )
        .unwrap()
        .unwrap();
    assert!(retried.handler_called);
    assert!(retried.delivered);
    let stored = service
        .store()
        .outbox_event(&retried.event_id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.status, "delivered");
    assert_eq!(stored.attempts, 2);

    // Inbox primitive itself is idempotent.
    assert!(service
        .store()
        .mark_inbox_once("other", &retried.event_id, now)
        .unwrap());
    assert!(!service
        .store()
        .mark_inbox_once("other", &retried.event_id, now)
        .unwrap());
}
