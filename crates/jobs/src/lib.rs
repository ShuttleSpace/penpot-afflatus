//! Durable job orchestration: workflow DAG validation, task leasing/failure retries, cancellation,
//! and at-least-once outbox dispatch with consumer inbox deduplication.
use chrono::{DateTime, Duration, Utc};
use di_application::{
    AppError, JobPort, OutboxDraft, OutboxRecord, TaskDraft, TaskRecord, TaskUpdate, WorkflowDraft,
    WorkflowRecord,
};
use di_domain::{backoff_seconds, validate_acyclic, OutboxEventId, TaskId, WorkflowTaskState};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq)]
pub struct DispatchResult {
    pub event_id: OutboxEventId,
    pub handler_called: bool,
    pub delivered: bool,
    pub retry_at: Option<DateTime<Utc>>,
}

pub struct JobService<S: JobPort> {
    store: S,
    lease_seconds: i64,
    retry_base_seconds: i64,
    retry_max_seconds: i64,
}

impl<S: JobPort> JobService<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            lease_seconds: 60,
            retry_base_seconds: 5,
            retry_max_seconds: 300,
        }
    }

    pub fn with_retry_bounds(
        mut self,
        lease_seconds: i64,
        retry_base_seconds: i64,
        retry_max_seconds: i64,
    ) -> Self {
        self.lease_seconds = lease_seconds.max(1);
        self.retry_base_seconds = retry_base_seconds.max(1);
        self.retry_max_seconds = retry_max_seconds.max(self.retry_base_seconds);
        self
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn create_workflow(
        &self,
        draft: &WorkflowDraft,
        now: DateTime<Utc>,
    ) -> Result<WorkflowRecord, AppError> {
        if draft.tasks.is_empty() {
            return Err(AppError::Validation("workflow has no tasks".into()));
        }
        let nodes: Vec<String> = draft
            .tasks
            .iter()
            .map(|t| t.id.as_str().to_string())
            .collect();
        let edges: Vec<(String, String)> = draft
            .edges
            .iter()
            .map(|(a, b)| (a.as_str().to_string(), b.as_str().to_string()))
            .collect();
        validate_acyclic(&nodes, &edges)?;
        let mut keys = HashSet::new();
        let mut idempotency_keys = HashSet::new();
        for task in &draft.tasks {
            if task.task_key.trim().is_empty() {
                return Err(AppError::Validation("empty task key".into()));
            }
            if !keys.insert(task.task_key.clone()) {
                return Err(AppError::Validation(format!(
                    "duplicate task key {}",
                    task.task_key
                )));
            }
            if !idempotency_keys.insert(task.idempotency_key.as_str().to_string()) {
                return Err(AppError::Validation(format!(
                    "duplicate idempotency key {}",
                    task.idempotency_key
                )));
            }
        }
        let outbox = [OutboxDraft {
            id: OutboxEventId::parse(format!("outbox-workflow-{}", draft.id.as_str()))?,
            aggregate_type: "workflow_run".into(),
            aggregate_id: draft.id.as_str().to_string(),
            event_type: "workflow.created".into(),
            dedupe_key: format!("workflow.created:{}", draft.id.as_str()),
            payload: serde_json::json!({
                "workflow_run_id": draft.id.as_str(),
                "project_id": draft.project_id.as_str(),
                "task_count": draft.tasks.len(),
            }),
            available_at: now,
        }];
        self.store.create_workflow(draft, now, &outbox)
    }

    pub fn get_workflow(
        &self,
        id: &di_domain::WorkflowRunId,
    ) -> Result<Option<WorkflowRecord>, AppError> {
        self.store.get_workflow(id)
    }

    pub fn list_tasks(
        &self,
        workflow_run_id: &di_domain::WorkflowRunId,
    ) -> Result<Vec<TaskRecord>, AppError> {
        self.store.list_tasks(workflow_run_id)
    }

    pub fn get_task(&self, id: &TaskId) -> Result<Option<TaskRecord>, AppError> {
        self.store.get_task(id)
    }

    /// Claim the next ready task (recovering expired leases first).
    pub fn claim_next(
        &self,
        owner: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<TaskRecord>, AppError> {
        self.store.claim_task(
            owner,
            now,
            self.lease_seconds,
            self.retry_base_seconds,
            self.retry_max_seconds,
        )
    }

    pub fn complete_task(
        &self,
        id: &TaskId,
        owner: &str,
        now: DateTime<Utc>,
        output_ref: Option<String>,
    ) -> Result<TaskRecord, AppError> {
        let task = self
            .store
            .get_task(id)?
            .ok_or_else(|| AppError::NotFound(format!("task {id}")))?;
        self.ensure_owned_running(&task, owner, now)?;
        let outbox = [OutboxDraft {
            id: OutboxEventId::parse(format!(
                "outbox-task-done-{}-{}",
                task.id.as_str(),
                task.attempts
            ))?,
            aggregate_type: "workflow_task".into(),
            aggregate_id: task.id.as_str().to_string(),
            event_type: "task.completed".into(),
            dedupe_key: format!("task.completed:{}:{}", task.id.as_str(), task.attempts),
            payload: serde_json::json!({
                "workflow_run_id": task.workflow_run_id.as_str(),
                "task_id": task.id.as_str(),
                "output_ref": output_ref,
            }),
            available_at: now,
        }];
        self.store.transition_task(
            id,
            WorkflowTaskState::Running,
            WorkflowTaskState::Succeeded,
            now,
            TaskUpdate {
                output_ref,
                error_json: None,
            },
            &outbox,
        )
    }

    pub fn fail_task(
        &self,
        id: &TaskId,
        owner: &str,
        now: DateTime<Utc>,
        error_code: &str,
    ) -> Result<TaskRecord, AppError> {
        let task = self
            .store
            .get_task(id)?
            .ok_or_else(|| AppError::NotFound(format!("task {id}")))?;
        self.ensure_owned_running(&task, owner, now)?;
        self.store.retry_task(
            id,
            owner,
            now,
            self.retry_base_seconds,
            self.retry_max_seconds,
            error_code,
        )
    }

    pub fn cancel_task(&self, id: &TaskId, now: DateTime<Utc>) -> Result<TaskRecord, AppError> {
        let outbox = [OutboxDraft {
            id: OutboxEventId::parse(format!("outbox-task-cancel-{}", id.as_str()))?,
            aggregate_type: "workflow_task".into(),
            aggregate_id: id.as_str().to_string(),
            event_type: "task.cancelled".into(),
            dedupe_key: format!("task.cancelled:{}", id.as_str()),
            payload: serde_json::json!({"task_id": id.as_str()}),
            available_at: now,
        }];
        self.store.request_cancel(id, now, &outbox)
    }

    fn ensure_owned_running(
        &self,
        task: &TaskRecord,
        owner: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        if task.state != WorkflowTaskState::Running {
            return Err(AppError::Conflict(format!(
                "task {} is not running (state {})",
                task.id,
                task.state.as_str()
            )));
        }
        if task.lease_owner.as_deref() != Some(owner) {
            return Err(AppError::Conflict(format!(
                "task {} lease is owned by another worker",
                task.id
            )));
        }
        if task
            .lease_expires_at
            .map(|expires| expires <= now)
            .unwrap_or(true)
        {
            return Err(AppError::Conflict(format!(
                "task {} lease expired",
                task.id
            )));
        }
        Ok(())
    }

    /// Claim one outbox event and invoke `handler` outside the database write transaction.
    /// A previously delivered event for the same consumer is skipped by the inbox record.
    /// Handler failures schedule a bounded-exponential backoff retry; delivery is at-least-once.
    pub fn dispatch_outbox<F>(
        &self,
        owner: &str,
        now: DateTime<Utc>,
        consumer: &str,
        mut handler: F,
    ) -> Result<Option<DispatchResult>, AppError>
    where
        F: FnMut(&OutboxRecord) -> Result<(), AppError>,
    {
        let Some(event) = self.store.claim_outbox(owner, now, self.lease_seconds)? else {
            return Ok(None);
        };
        if self.store.inbox_contains(consumer, &event.id)? {
            self.store.finish_outbox_delivered(&event.id, owner, now)?;
            return Ok(Some(DispatchResult {
                event_id: event.id,
                handler_called: false,
                delivered: true,
                retry_at: None,
            }));
        }
        match handler(&event) {
            Ok(()) => {
                self.store.mark_inbox_once(consumer, &event.id, now)?;
                self.store.finish_outbox_delivered(&event.id, owner, now)?;
                Ok(Some(DispatchResult {
                    event_id: event.id,
                    handler_called: true,
                    delivered: true,
                    retry_at: None,
                }))
            }
            Err(err) => {
                let retry_at = now
                    + Duration::seconds(backoff_seconds(
                        event.attempts.max(1),
                        self.retry_base_seconds,
                        self.retry_max_seconds,
                    ));
                self.store
                    .finish_outbox_retry(&event.id, owner, now, retry_at, err.code())?;
                Ok(Some(DispatchResult {
                    event_id: event.id,
                    handler_called: true,
                    delivered: false,
                    retry_at: Some(retry_at),
                }))
            }
        }
    }
}

/// Convenience guard: ensure task drafts passed to create have unique ids/keys before calling.
pub fn validate_task_drafts(tasks: &[TaskDraft]) -> Result<(), AppError> {
    let mut ids = HashSet::new();
    let mut keys = HashSet::new();
    for task in tasks {
        if !ids.insert(task.id.as_str().to_string()) {
            return Err(AppError::Validation(format!(
                "duplicate task id {}",
                task.id
            )));
        }
        if !keys.insert(task.task_key.clone()) {
            return Err(AppError::Validation(format!(
                "duplicate task key {}",
                task.task_key
            )));
        }
    }
    Ok(())
}
