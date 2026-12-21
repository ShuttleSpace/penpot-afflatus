//! Application use cases, authorization orchestration and persistence ports.
//! Transport adapters (desktop, CLI, REST, MCP) call this facade and contain no business policy.
pub mod phase2;
pub mod phase3;
pub mod phase4;
use chrono::{DateTime, Utc};
use di_domain::{
    AssetId, AuthorizationRequest, Grant, IdempotencyKey, Operation, OriginKind, OutboxEventId,
    PolicyDenial, PolicySnapshotId, Sha256Digest, SourceId, SourcePolicy, SubjectType,
};
use std::collections::HashSet;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppError {
    Validation(String),
    NotFound(String),
    Forbidden(String),
    PolicyBlocked(String),
    Conflict(String),
    Storage(String),
    Provider(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Validation(_) => "VALIDATION_ERROR",
            Self::NotFound(_) => "NOT_FOUND",
            Self::Forbidden(_) => "FORBIDDEN",
            Self::PolicyBlocked(_) => "POLICY_BLOCKED",
            Self::Conflict(_) => "CONFLICT",
            Self::Storage(_) => "STORAGE_ERROR",
            Self::Provider(_) => "PROVIDER_ERROR",
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(s) => write!(f, "validation error: {s}"),
            Self::NotFound(s) => write!(f, "not found: {s}"),
            Self::Forbidden(s) => write!(f, "forbidden: {s}"),
            Self::PolicyBlocked(s) => write!(f, "policy blocked: {s}"),
            Self::Conflict(s) => write!(f, "conflict: {s}"),
            Self::Storage(s) => write!(f, "storage error: {s}"),
            Self::Provider(s) => write!(f, "provider error: {s}"),
        }
    }
}

impl std::error::Error for AppError {}

impl From<di_domain::DomainError> for AppError {
    fn from(value: di_domain::DomainError) -> Self {
        match value {
            di_domain::DomainError::PolicyDenied(code) => Self::PolicyBlocked(code),
            other => Self::Validation(other.to_string()),
        }
    }
}

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

pub struct FixedClock(pub DateTime<Utc>);
impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.0
    }
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
    pub id: String,
    pub actor_type: SubjectType,
    pub actor_id: String,
    pub action: String,
    pub resource_type: String,
    pub resource_id: String,
    pub outcome: String,
    pub reason_code: Option<String>,
    pub request_id: Option<String>,
    pub payload_redacted: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxDraft {
    pub id: OutboxEventId,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub event_type: String,
    pub dedupe_key: String,
    pub payload: serde_json::Value,
    pub available_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRightsRecord {
    pub asset_id: AssetId,
    /// Policy attached directly to this asset (child policy, or the root source policy).
    pub policy_snapshot_id: Option<PolicySnapshotId>,
    pub origin: OriginKind,
    pub policy_invalidated_at: Option<DateTime<Utc>>,
    pub retention_until: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevocationRequest {
    pub actor_type: SubjectType,
    pub actor_id: String,
    pub source_id: SourceId,
    pub request_id: Option<String>,
    pub now: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevocationOutcome {
    pub outbox_ids: Vec<OutboxEventId>,
    pub audit_id: String,
    pub affected_assets: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevocationAudit {
    pub id: String,
    pub actor_type: SubjectType,
    pub actor_id: String,
    pub source_id: SourceId,
    pub request_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// Persistence port used by application use cases. Implementations own transactions and SQL.
pub trait RightsPort: Send + Sync {
    fn get_policy(&self, id: &PolicySnapshotId) -> Result<Option<SourcePolicy>, AppError>;
    fn get_asset_rights(&self, asset_id: &AssetId) -> Result<Option<AssetRightsRecord>, AppError>;
    fn get_asset_parents(&self, asset_id: &AssetId) -> Result<Vec<AssetId>, AppError>;
    fn list_grants(
        &self,
        subject_type: SubjectType,
        subject_id: &str,
    ) -> Result<Vec<Grant>, AppError>;
    fn append_audit(&self, event: &AuditEvent) -> Result<(), AppError>;
    /// Atomically revoke every policy of the source, invalidate dependent data, enqueue outbox work
    /// items and append the audit event. Must execute in one database transaction.
    fn apply_source_revocation(
        &self,
        request: &RevocationRequest,
        outbox: &[OutboxDraft],
        audit: &AuditEvent,
    ) -> Result<RevocationOutcome, AppError>;
}

/// Marker supertrait for the facade backend. Adapters depend on this, never on SQL.
pub trait ApplicationStore: RightsPort {}
impl<T: RightsPort> ApplicationStore for T {}

const REDACTED: &str = "[REDACTED]";

/// Recursively redact credential-like fields before any audit/log persistence.
pub fn redact_json(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, val) in map {
                let lower = key.to_ascii_lowercase();
                if lower.contains("secret")
                    || lower.contains("token")
                    || lower.contains("password")
                    || lower.contains("authorization")
                    || lower.contains("api_key")
                    || lower.contains("apikey")
                    || lower.contains("cookie")
                    || lower.contains("credential")
                    || lower.contains("private_key")
                {
                    out.insert(key.clone(), serde_json::Value::String(REDACTED.into()));
                } else {
                    out.insert(key.clone(), redact_json(val));
                }
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(redact_json).collect())
        }
        serde_json::Value::String(s) => {
            // Redact obvious URL userinfo credentials and bearer tokens in free text.
            let mut text = s.clone();
            if let Some(scheme) = text.find("://") {
                let after = scheme + 3;
                if let Some(at_rel) = text[after..].find('@') {
                    let at = after + at_rel;
                    if !text[after..at].contains('/') {
                        text.replace_range(after..at, REDACTED);
                    }
                }
            }
            for marker in ["Bearer ", "bearer "] {
                if let Some(pos) = text.find(marker) {
                    let start = pos + marker.len();
                    let end = text[start..]
                        .find(|c: char| c.is_whitespace())
                        .map(|i| start + i)
                        .unwrap_or(text.len());
                    text.replace_range(start..end, REDACTED);
                }
            }
            serde_json::Value::String(text)
        }
        other => other.clone(),
    }
}

fn subject_has_grant(
    grants: &[Grant],
    now: DateTime<Utc>,
    capability: &str,
    action: &str,
    resource_id: &str,
) -> bool {
    grants
        .iter()
        .any(|g| g.is_active(now) && g.permits(capability, action, resource_id))
}

fn policy_denied(denial: PolicyDenial) -> AppError {
    AppError::PolicyBlocked(denial.code().to_string())
}

pub struct Application<S: RightsPort> {
    store: S,
    clock: Box<dyn Clock>,
}

impl<S: RightsPort> Application<S> {
    pub fn new(store: S, clock: Box<dyn Clock>) -> Self {
        Self { store, clock }
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn now(&self) -> DateTime<Utc> {
        self.clock.now()
    }

    fn audit(
        &self,
        subject_type: SubjectType,
        subject_id: &str,
        action: &str,
        resource_type: &str,
        resource_id: &str,
        outcome: &str,
        reason_code: Option<String>,
        request_id: Option<String>,
        payload: serde_json::Value,
    ) -> Result<AuditEvent, AppError> {
        let event = AuditEvent {
            id: format!("audit-{}", uuid_like()),
            actor_type: subject_type,
            actor_id: subject_id.to_string(),
            action: action.to_string(),
            resource_type: resource_type.to_string(),
            resource_id: resource_id.to_string(),
            outcome: outcome.to_string(),
            reason_code,
            request_id,
            payload_redacted: redact_json(&payload),
            created_at: self.now(),
        };
        self.store.append_audit(&event)?;
        Ok(event)
    }

    /// Authorize a capability grant. Every adapter goes through the same check.
    pub fn authorize(
        &self,
        subject_type: SubjectType,
        subject_id: &str,
        request: AuthorizationRequest<'_>,
    ) -> Result<(), AppError> {
        let now = self.now();
        let grants = self.store.list_grants(subject_type, subject_id)?;
        if subject_has_grant(
            &grants,
            now,
            request.capability,
            request.action,
            request.resource_id,
        ) {
            Ok(())
        } else {
            let _ = self.audit(
                subject_type,
                subject_id,
                request.action,
                "authorization",
                request.resource_id,
                "denied",
                Some("CAPABILITY_NOT_GRANTED".into()),
                None,
                serde_json::json!({"capability": request.capability}),
            );
            Err(AppError::Forbidden("CAPABILITY_NOT_GRANTED".into()))
        }
    }

    /// Read/process an asset with grant + origin policy + full ancestor lineage intersection.
    pub fn check_asset_access(
        &self,
        subject_type: SubjectType,
        subject_id: &str,
        asset_id: &AssetId,
        operation: Operation,
        request_id: Option<String>,
    ) -> Result<(), AppError> {
        let result = self.check_asset_access_inner(subject_type, subject_id, asset_id, operation);
        let (outcome, reason) = match &result {
            Ok(()) => ("allowed", None),
            Err(err) => ("denied", Some(err.code().to_string())),
        };
        let _ = self.audit(
            subject_type,
            subject_id,
            operation.as_str(),
            "asset",
            asset_id.as_str(),
            outcome,
            reason,
            request_id,
            serde_json::json!({"operation": operation.as_str(), "asset_id": asset_id.as_str()}),
        );
        result
    }

    fn check_asset_access_inner(
        &self,
        subject_type: SubjectType,
        subject_id: &str,
        asset_id: &AssetId,
        operation: Operation,
    ) -> Result<(), AppError> {
        let now = self.now();
        let grants = self.store.list_grants(subject_type, subject_id)?;
        if !subject_has_grant(
            &grants,
            now,
            "asset.read",
            operation.as_str(),
            asset_id.as_str(),
        ) {
            return Err(AppError::PolicyBlocked("CAPABILITY_NOT_GRANTED".into()));
        }

        // Collect every ancestor policy plus this asset's own optional policy.
        let mut flags = Vec::new();
        let mut own_policy: Option<SourcePolicy> = None;
        let mut visiting = HashSet::new();
        let mut visited = HashSet::new();
        self.collect_effective_policies(
            asset_id,
            true,
            operation,
            now,
            &mut visiting,
            &mut visited,
            &mut flags,
            &mut own_policy,
        )?;

        if flags.is_empty() {
            return Err(policy_denied(PolicyDenial::Missing));
        }
        let intersection = di_domain::OperationFlags::intersect_all(&flags);
        if let Some(own) = &own_policy {
            let parent_flags: Vec<_> = flags[..flags.len().saturating_sub(1)].to_vec();
            if !parent_flags.is_empty() {
                let parent_intersection = di_domain::OperationFlags::intersect_all(&parent_flags);
                if !own.permissions.is_within(&parent_intersection) {
                    return Err(AppError::PolicyBlocked("POLICY_BROADENS_PARENT".into()));
                }
            }
        }
        if !intersection.allow(operation) {
            return Err(policy_denied(PolicyDenial::PermissionNotGranted));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_effective_policies(
        &self,
        asset_id: &AssetId,
        is_target: bool,
        operation: Operation,
        now: DateTime<Utc>,
        visiting: &mut HashSet<AssetId>,
        visited: &mut HashSet<AssetId>,
        flags: &mut Vec<di_domain::OperationFlags>,
        own_policy: &mut Option<SourcePolicy>,
    ) -> Result<(), AppError> {
        if visiting.contains(asset_id) {
            return Err(AppError::PolicyBlocked("LINEAGE_CYCLE".into()));
        }
        if visited.contains(asset_id) {
            return Ok(());
        }
        visiting.insert(asset_id.clone());
        let record = self
            .store
            .get_asset_rights(asset_id)?
            .ok_or_else(|| policy_denied(PolicyDenial::Missing))?;
        if record.policy_invalidated_at.is_some() {
            return Err(AppError::PolicyBlocked("POLICY_INVALIDATED".into()));
        }
        if let Some(retention) = record.retention_until {
            if retention <= now {
                return Err(policy_denied(PolicyDenial::Expired));
            }
        }
        if record.origin == OriginKind::Unknown {
            return Err(policy_denied(PolicyDenial::UnknownOrigin));
        }

        let parents = self.store.get_asset_parents(asset_id)?;
        for parent in &parents {
            self.collect_effective_policies(
                parent, false, operation, now, visiting, visited, flags, own_policy,
            )?;
        }

        match &record.policy_snapshot_id {
            Some(policy_id) => {
                let policy = self
                    .store
                    .get_policy(policy_id)?
                    .ok_or_else(|| policy_denied(PolicyDenial::Missing))?;
                policy.evaluate(operation, now).map_err(policy_denied)?;
                if is_target {
                    *own_policy = Some(policy.clone());
                }
                flags.push(policy.permissions);
            }
            None => {
                if parents.is_empty() {
                    return Err(policy_denied(PolicyDenial::Missing));
                }
            }
        }
        visiting.remove(asset_id);
        visited.insert(asset_id.clone());
        Ok(())
    }

    /// Revoke a source. Requires an explicit grant; application creates outbox work items and
    /// one audit record; the port commits all effects atomically.
    pub fn revoke_source(
        &self,
        subject_type: SubjectType,
        subject_id: &str,
        source_id: &SourceId,
        request_id: Option<String>,
    ) -> Result<RevocationOutcome, AppError> {
        let now = self.now();
        let grants = self.store.list_grants(subject_type, subject_id)?;
        if !subject_has_grant(&grants, now, "source.revoke", "revoke", source_id.as_str()) {
            let _ = self.audit(
                subject_type,
                subject_id,
                "source.revoke",
                "source",
                source_id.as_str(),
                "denied",
                Some("CAPABILITY_NOT_GRANTED".into()),
                request_id,
                serde_json::json!({"source_id": source_id.as_str(), "api_token": "never-log-me"}),
            );
            return Err(AppError::Forbidden("CAPABILITY_NOT_GRANTED".into()));
        }
        let request = RevocationRequest {
            actor_type: subject_type,
            actor_id: subject_id.to_string(),
            source_id: source_id.clone(),
            request_id: request_id.clone(),
            now,
        };
        let event_id = OutboxEventId::parse(format!("outbox-revoke-{}", uuid_like()))?;
        let outbox = vec![
            OutboxDraft {
                id: event_id.clone(),
                aggregate_type: "source".into(),
                aggregate_id: source_id.to_string(),
                event_type: "source.revoked".into(),
                dedupe_key: format!("source.revoked:{}:{}", source_id, event_id),
                payload: serde_json::json!({"source_id": source_id.as_str()}),
                available_at: now,
            },
            OutboxDraft {
                id: OutboxEventId::parse(format!("outbox-purge-{}", uuid_like()))?,
                aggregate_type: "source".into(),
                aggregate_id: source_id.to_string(),
                event_type: "asset.purge_requested".into(),
                dedupe_key: format!("asset.purge:{}:{}", source_id, now.timestamp_millis()),
                payload: serde_json::json!({"source_id": source_id.as_str(), "mode": "purge_binaries_and_derivatives"}),
                available_at: now,
            },
            OutboxDraft {
                id: OutboxEventId::parse(format!("outbox-invalidate-{}", uuid_like()))?,
                aggregate_type: "source".into(),
                aggregate_id: source_id.to_string(),
                event_type: "derivative.invalidate_requested".into(),
                dedupe_key: format!(
                    "derivative.invalidate:{}:{}",
                    source_id,
                    now.timestamp_millis()
                ),
                payload: serde_json::json!({"source_id": source_id.as_str(), "targets": ["fts", "vector", "cache", "evidence"]}),
                available_at: now,
            },
        ];
        let audit_event = AuditEvent {
            id: format!("audit-revoke-{}", uuid_like()),
            actor_type: subject_type,
            actor_id: subject_id.to_string(),
            action: "source.revoke".into(),
            resource_type: "source".into(),
            resource_id: source_id.to_string(),
            outcome: "succeeded".into(),
            reason_code: None,
            request_id,
            payload_redacted: redact_json(
                &serde_json::json!({"source_id": source_id.as_str(), "credentials": "never-log-me"}),
            ),
            created_at: now,
        };
        self.store
            .apply_source_revocation(&request, &outbox, &audit_event)
    }
}

fn uuid_like() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{:x}", nanos, seq)
}

/// Idempotency request/response record port helpers used by durable write use cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyRecord {
    pub id: String,
    pub scope: String,
    pub key: IdempotencyKey,
    pub request_hash: Sha256Digest,
    pub contract_version: String,
    pub status: String,
    pub response_json: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// Durable workflow / outbox ports (implemented by storage; orchestrated by jobs)
// ---------------------------------------------------------------------------
use di_domain::{TaskId, WorkflowRunId, WorkflowTaskState};

#[derive(Debug, Clone)]
pub struct TaskDraft {
    pub id: TaskId,
    pub task_key: String,
    pub task_type: String,
    pub idempotency_key: IdempotencyKey,
    pub input_json: serde_json::Value,
    pub max_attempts: u32,
}

#[derive(Debug, Clone)]
pub struct WorkflowDraft {
    pub id: WorkflowRunId,
    pub project_id: di_domain::ProjectId,
    pub workflow_type: String,
    pub tasks: Vec<TaskDraft>,
    pub edges: Vec<(TaskId, TaskId)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskRecord {
    pub id: TaskId,
    pub workflow_run_id: WorkflowRunId,
    pub task_key: String,
    pub task_type: String,
    pub state: WorkflowTaskState,
    pub idempotency_key: IdempotencyKey,
    pub input_json: serde_json::Value,
    pub output_ref: Option<String>,
    pub attempts: u32,
    pub max_attempts: u32,
    pub available_at: DateTime<Utc>,
    pub lease_owner: Option<String>,
    pub lease_expires_at: Option<DateTime<Utc>>,
    pub error_json: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WorkflowRecord {
    pub id: WorkflowRunId,
    pub project_id: di_domain::ProjectId,
    pub workflow_type: String,
    pub status: String,
    pub current_stage: String,
    pub context_version: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutboxRecord {
    pub id: OutboxEventId,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub event_type: String,
    pub dedupe_key: String,
    pub payload: serde_json::Value,
    pub status: String,
    pub attempts: u32,
    pub available_at: DateTime<Utc>,
    pub lease_owner: Option<String>,
    pub lease_expires_at: Option<DateTime<Utc>>,
    pub last_error_code: Option<String>,
    pub created_at: DateTime<Utc>,
    pub delivered_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default)]
pub struct TaskUpdate {
    pub output_ref: Option<String>,
    pub error_json: Option<serde_json::Value>,
}

pub trait JobPort: Send + Sync {
    /// Atomically create workflow run, tasks, edges and initial outbox events.
    fn create_workflow(
        &self,
        draft: &WorkflowDraft,
        now: DateTime<Utc>,
        outbox: &[OutboxDraft],
    ) -> Result<WorkflowRecord, AppError>;
    fn get_workflow(&self, id: &WorkflowRunId) -> Result<Option<WorkflowRecord>, AppError>;
    fn list_tasks(&self, workflow_run_id: &WorkflowRunId) -> Result<Vec<TaskRecord>, AppError>;
    fn get_task(&self, id: &TaskId) -> Result<Option<TaskRecord>, AppError>;
    /// Recover expired leases and claim the next ready task atomically, setting a fresh lease.
    fn claim_task(
        &self,
        owner: &str,
        now: DateTime<Utc>,
        lease_seconds: i64,
        retry_base_seconds: i64,
        retry_max_seconds: i64,
    ) -> Result<Option<TaskRecord>, AppError>;
    fn transition_task(
        &self,
        id: &TaskId,
        expected_from: WorkflowTaskState,
        to: WorkflowTaskState,
        now: DateTime<Utc>,
        update: TaskUpdate,
        outbox: &[OutboxDraft],
    ) -> Result<TaskRecord, AppError>;
    /// Requeue a running task after a recorded failure (bounded retry with backoff) or mark it
    /// failed once attempts are exhausted.
    fn retry_task(
        &self,
        id: &TaskId,
        owner: &str,
        now: DateTime<Utc>,
        retry_base_seconds: i64,
        retry_max_seconds: i64,
        error_code: &str,
    ) -> Result<TaskRecord, AppError>;
    fn request_cancel(
        &self,
        id: &TaskId,
        now: DateTime<Utc>,
        outbox: &[OutboxDraft],
    ) -> Result<TaskRecord, AppError>;
    fn claim_outbox(
        &self,
        owner: &str,
        now: DateTime<Utc>,
        lease_seconds: i64,
    ) -> Result<Option<OutboxRecord>, AppError>;
    fn finish_outbox_delivered(
        &self,
        id: &OutboxEventId,
        owner: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError>;
    fn finish_outbox_retry(
        &self,
        id: &OutboxEventId,
        owner: &str,
        now: DateTime<Utc>,
        retry_at: DateTime<Utc>,
        error_code: &str,
    ) -> Result<(), AppError>;
    fn outbox_event(&self, id: &OutboxEventId) -> Result<Option<OutboxRecord>, AppError>;
    /// Returns true when this consumer has not seen the event before; false for duplicate.
    fn mark_inbox_once(
        &self,
        consumer: &str,
        event_id: &OutboxEventId,
        now: DateTime<Utc>,
    ) -> Result<bool, AppError>;
    fn inbox_contains(&self, consumer: &str, event_id: &OutboxEventId) -> Result<bool, AppError>;
}
