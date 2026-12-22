//! Production ToolExecutor: every MCP data tool maps to persisted workspace data and the
//! verified Penpot gateway. No canned fixtures or raw execute-code path is reachable here.
use crate::phase2::Workspace;
use chrono::Utc;
use di_application::phase2::ImportFileInput;
use di_application::phase3::{
    ObservationService, Phase3Store, ReferenceLockRequest, ResearchBoardService,
};
use di_application::{AppError, RightsPort};
use di_domain::{
    AnalysisCapability, AnalysisTask, EntityKind, OperationFlags, OriginKind, ProjectId,
    Sha256Digest, SubjectType,
};
use di_mcp::ToolExecutor;
use di_mcp::auth::Caller;
use di_mcp::dto;
use di_penpot::apply::{self, ApplyError};
use di_penpot::bridge::ScriptBridge;
use di_penpot::changeset::{self, CompileRequest, Ownership};
use di_penpot::inspect::Gateway;
use di_penpot::session::SessionRef;
use di_penpot::snapshot::Snapshot;
use di_retrieval::LibraryQuery;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub struct PenpotRuntime {
    pub session_id: String,
    pub base_url: String,
    pub file_ref: String,
    pub project_ref: String,
    pub bridge_argv: Vec<String>,
    pub page_name: Option<String>,
    pub timeout_ms: u64,
}

impl PenpotRuntime {
    pub fn session_ref(&self) -> SessionRef {
        SessionRef {
            session_id: self.session_id.clone(),
            base_url: self.base_url.clone(),
            file_ref: self.file_ref.clone(),
            project_ref: self.project_ref.clone(),
            credential_service: "penpot-mcp".into(),
        }
    }
    fn gateway(&self) -> Result<Gateway<ScriptBridge>, AppError> {
        let mut bridge = ScriptBridge::new(self.bridge_argv.clone(), self.file_ref.clone());
        bridge.timeout_ms = self.timeout_ms.max(1);
        Gateway::connect(bridge, self.session_ref())
            .map_err(|e| AppError::Provider(format!("PENPOT_UNAVAILABLE: {e}")))
    }
}

#[derive(Debug, Clone)]
pub struct HandoffRuntime {
    pub bundle_root: std::path::PathBuf,
    pub asset_root: std::path::PathBuf,
    pub asset_namespace: String,
}

pub struct WorkbenchToolExecutor {
    workspace: Workspace,
    penpot: Option<PenpotRuntime>,
    handoff: Option<HandoffRuntime>,
}

impl WorkbenchToolExecutor {
    pub fn new(workspace: Workspace) -> Self {
        Self {
            workspace,
            penpot: None,
            handoff: None,
        }
    }
    pub fn with_penpot(mut self, runtime: PenpotRuntime) -> Self {
        self.penpot = Some(runtime);
        self
    }
    pub fn with_handoff(mut self, runtime: HandoffRuntime) -> Self {
        self.handoff = Some(runtime);
        self
    }
    /// Build from the deployment environment. Secrets are never accepted here: the bridge argv
    /// points at the helper that owns credentials.
    pub fn from_env(workspace: Workspace) -> Result<Self, AppError> {
        let mut out = Self::new(workspace);
        if let Ok(argv) = std::env::var("DIW_PENPOT_BRIDGE_ARGV") {
            let argv: Vec<String> = serde_json::from_str(&argv)
                .map_err(|e| AppError::Validation(format!("DIW_PENPOT_BRIDGE_ARGV: {e}")))?;
            if argv.is_empty() {
                return Err(AppError::Validation(
                    "DIW_PENPOT_BRIDGE_ARGV is empty".into(),
                ));
            }
            let get = |k: &str| {
                std::env::var(k).map_err(|_| AppError::Validation(format!("missing {k}")))
            };
            out.penpot = Some(PenpotRuntime {
                session_id: get("DIW_PENPOT_SESSION_ID")?,
                base_url: get("DIW_PENPOT_BASE_URL")?,
                file_ref: get("DIW_PENPOT_FILE_REF")?,
                project_ref: get("DIW_PENPOT_PROJECT_REF")?,
                bridge_argv: argv,
                page_name: std::env::var("DIW_PENPOT_PAGE").ok(),
                timeout_ms: std::env::var("DIW_PENPOT_TIMEOUT_MS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(30_000),
            });
        }
        if let (Ok(bundles), Ok(assets)) = (
            std::env::var("DIW_HANDOFF_BUNDLE_ROOT"),
            std::env::var("DIW_ASSET_ROOT"),
        ) {
            out.handoff = Some(HandoffRuntime {
                bundle_root: bundles.into(),
                asset_root: assets.into(),
                asset_namespace: std::env::var("DIW_ASSET_NAMESPACE")
                    .unwrap_or_else(|_| "handoff".into()),
            });
        }
        Ok(out)
    }
    /// Read-only store access for integration setup/assertions; writes stay behind use cases.
    pub fn workspace_store_for_test(&self) -> &di_storage::SqliteStore {
        self.workspace.store()
    }
    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    pub fn penpot_configured(&self) -> bool {
        self.penpot.is_some()
            || self
                .workspace
                .get_penpot_settings()
                .map(|s| s.configured)
                .unwrap_or(false)
    }

    pub fn handoff_configured(&self) -> bool {
        self.handoff.is_some()
    }

    fn effective_penpot(&self) -> Result<Option<PenpotRuntime>, AppError> {
        if let Some(rt) = &self.penpot {
            return Ok(Some(rt.clone()));
        }
        Ok(self.workspace.get_penpot_settings()?.runtime())
    }
    fn penpot(&self) -> Result<PenpotRuntime, AppError> {
        self.effective_penpot()?.ok_or_else(|| {
            AppError::Validation("Penpot session runtime is not configured".into())
        })
    }
    fn storage(e: impl std::fmt::Display) -> AppError {
        AppError::Storage(e.to_string())
    }
    fn now_id(prefix: &str) -> String {
        let now = Utc::now();
        format!(
            "{prefix}-{}-{}",
            now.timestamp_millis(),
            now.timestamp_subsec_nanos()
        )
    }
    fn project_json(p: &di_domain::Project) -> Value {
        json!({"id": p.id.as_str(), "name": p.name, "status": p.status.as_str(), "version": p.version,
               "created_at": p.created_at, "updated_at": p.updated_at, "archived_at": p.archived_at})
    }
    fn brief_json(b: &di_domain::DesignBrief) -> Value {
        json!({"project_id": b.project_id.as_str(), "facts": b.facts, "assumptions": b.assumptions,
               "unknowns": b.unknowns, "version": b.version, "updated_by": b.updated_by, "updated_at": b.updated_at})
    }
    fn task_json(t: &AnalysisTask) -> Value {
        json!({"id": t.id, "project_id": t.project_id, "entity_id": t.entity_id,
               "entity_kind": t.entity_kind.as_str(), "asset_id": t.asset_id,
               "capability": t.capability.as_str(), "status": t.status.as_str(), "attempts": t.attempts,
               "max_attempts": t.max_attempts, "idempotency_key": t.idempotency_key,
               "input_ref": t.input_ref, "source_ref": t.source_ref, "policy_snapshot_id": t.policy_snapshot_id,
               "metadata": t.metadata, "error": t.error, "created_at": t.created_at, "updated_at": t.updated_at})
    }
    fn library_record_json(r: &di_retrieval::LibraryRecord) -> Value {
        json!({"entity_type": r.entity_type, "entity_id": r.entity_id, "title": r.title, "body": r.body,
               "tags": r.tags, "provenance": r.provenance, "rights_state": r.rights_state,
               "can_index_text": r.can_index_text, "confidence": r.confidence,
               "policy_snapshot_id": r.policy_snapshot_id, "updated_at": r.updated_at})
    }
    fn workflow_get(&self, run_id: &str, project_id: &str) -> Result<Value, AppError> {
        let conn = self.workspace.store().conn();
        let row = conn.query_row(
            "SELECT id, project_id, workflow_type, current_stage, status, context_version, checkpoint_json, created_at, updated_at
             FROM workflow_runs WHERE id = ?1 AND project_id = ?2",
            params![run_id, project_id],
            |r| Ok(json!({
                "run_id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?,
                "workflow_type": r.get::<_, String>(2)?, "current_stage": r.get::<_, String>(3)?,
                "status": r.get::<_, String>(4)?, "version": r.get::<_, u32>(5)?,
                "checkpoint": serde_json::from_str::<Value>(&r.get::<_, String>(6)?).unwrap_or(Value::Null),
                "created_at": r.get::<_, String>(7)?, "updated_at": r.get::<_, String>(8)?
            })),
        ).optional().map_err(Self::storage)?;
        row.ok_or_else(|| AppError::NotFound(format!("workflow run {run_id}")))
    }
}

impl ToolExecutor for WorkbenchToolExecutor {
    fn execute(&self, use_case: &str, caller: &Caller, args: Value) -> Result<Value, AppError> {
        match use_case {
            "project.list" => {
                let _: dto::EmptyArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let projects = self.workspace.list_projects()?;
                Ok(Value::Array(
                    projects.iter().map(Self::project_json).collect(),
                ))
            }
            "project.get" => {
                let a: dto::ProjectArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let id = ProjectId::parse(a.project_id.as_str())?;
                Ok(Self::project_json(&self.workspace.get_project(&id)?))
            }
            "project.create" => {
                let a: dto::CreateProjectArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                Ok(Self::project_json(&self.workspace.create_project(&a.name)?))
            }
            "brief.get" => {
                let a: dto::ProjectArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let id = ProjectId::parse(a.project_id.as_str())?;
                Ok(self
                    .workspace
                    .get_brief(&id)?
                    .as_ref()
                    .map(Self::brief_json)
                    .unwrap_or(Value::Null))
            }
            "brief.update" => {
                let a: dto::UpdateBriefArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let id = ProjectId::parse(a.project_id.as_str())?;
                let obj = a.content.as_object().ok_or_else(|| {
                    AppError::Validation("brief content must be an object".into())
                })?;
                let list = |k: &str| -> Result<Vec<String>, AppError> {
                    match obj.get(k) {
                        None => Ok(Vec::new()),
                        Some(v) => serde_json::from_value(v.clone()).map_err(|_| {
                            AppError::Validation(format!("brief {k} must be a string array"))
                        }),
                    }
                };
                let brief = self.workspace.save_brief(
                    &id,
                    &caller.subject_id,
                    list("facts")?,
                    list("assumptions")?,
                    list("unknowns")?,
                    if a.expected_version == 0 {
                        None
                    } else {
                        Some(a.expected_version)
                    },
                )?;
                Ok(Self::brief_json(&brief))
            }
            "design.search" => {
                let a: dto::SearchArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let query = LibraryQuery {
                    entity_types: a.entity_types,
                    text: a.text,
                    ..LibraryQuery::default()
                };
                let page = self
                    .workspace
                    .library_search(&query, a.cursor.as_deref(), a.limit)?;
                Ok(
                    json!({"items": page.items.iter().map(Self::library_record_json).collect::<Vec<_>>(), "next_cursor": page.next_cursor}),
                )
            }
            "design.get_app" | "design.get_screen" | "design.get_flow" | "design.get_pattern" => {
                let a: dto::EntityArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let expected = use_case.trim_start_matches("design.get_");
                if a.entity_type != expected {
                    return Err(AppError::Validation(format!(
                        "entity_type must be {expected}"
                    )));
                }
                let d = self
                    .workspace
                    .library_detail(&a.entity_type, a.entity_id.as_str())?;
                Ok(
                    json!({"record": Self::library_record_json(&d.record), "provenance": d.provenance, "rights_state": d.rights_state, "confidence": d.confidence}),
                )
            }
            "evidence.list" => {
                let a: dto::EvidenceArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let pid = a.project_id.as_str();
                let conn = self.workspace.store().conn();
                let mut stmt = conn.prepare(
                    "SELECT e.id, e.claim, e.source_type, e.source_ref, e.source_url, e.captured_at,
                            e.verification_status, e.confidence, e.policy_snapshot_id, e.policy_invalidated_at,
                            e.created_at
                     FROM evidence e
                     WHERE EXISTS (SELECT 1 FROM assets a JOIN source_policies sp ON sp.id = e.policy_snapshot_id WHERE a.project_id = ?1)
                        OR EXISTS (SELECT 1 FROM design_decisions d WHERE d.project_id = ?1)
                        OR ?2 = '' LIMIT 500"
                ).map_err(Self::storage)?;
                let rows = stmt.query_map(params![pid, pid], |r| Ok(json!({
                    "id": r.get::<_, String>(0)?, "claim": r.get::<_, String>(1)?,
                    "source_type": r.get::<_, String>(2)?, "source_ref": r.get::<_, String>(3)?,
                    "source_url": r.get::<_, Option<String>>(4)?, "captured_at": r.get::<_, String>(5)?,
                    "verification_status": r.get::<_, String>(6)?, "confidence": r.get::<_, f64>(7)?,
                    "policy_snapshot_id": r.get::<_, Option<String>>(8)?,
                    "policy_invalidated_at": r.get::<_, Option<String>>(9)?,
                    "created_at": r.get::<_, String>(10)?
                }))).map_err(Self::storage)?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r.map_err(Self::storage)?);
                }
                Ok(Value::Array(out))
            }
            "analysis.get" => {
                let a: dto::EntityArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let task = self
                    .workspace
                    .store()
                    .get_analysis_task(a.entity_id.as_str())?
                    .ok_or_else(|| {
                        AppError::NotFound(format!("analysis task {}", a.entity_id.as_str()))
                    })?;
                Ok(Self::task_json(&task))
            }
            "analysis.submit" => {
                let a: dto::AnalysisArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let kind = EntityKind::parse("asset").map_err(AppError::from)?;
                let cap = AnalysisCapability::parse(&a.capability).map_err(AppError::from)?;
                let policy = di_domain::PolicySnapshotId::parse(a.policy_snapshot_id.as_str())?;
                if self.workspace.store().get_policy(&policy)?.is_none() {
                    return Err(AppError::PolicyBlocked("POLICY_MISSING".into()));
                }
                if let Some(existing) = self
                    .workspace
                    .store()
                    .get_analysis_task_by_key(&a.idempotency_key)?
                {
                    if existing.project_id != a.project_id.as_str() {
                        return Err(AppError::Conflict(
                            "idempotency key belongs to another project".into(),
                        ));
                    }
                    return Ok(Self::task_json(&existing));
                }
                let now = Utc::now();
                let task = AnalysisTask::new(
                    Self::now_id("task"),
                    a.project_id.as_str(),
                    a.entity_id.as_str(),
                    kind,
                    None,
                    cap,
                    3,
                    a.idempotency_key,
                    a.input_ref,
                    a.source_ref,
                    a.policy_snapshot_id.as_str(),
                    a.payload,
                    now,
                )?;
                self.workspace.store().insert_analysis_task(&task)?;
                Ok(Self::task_json(&task))
            }
            "analysis.submit_result" => {
                let a: dto::AnalysisArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let task = self
                    .workspace
                    .store()
                    .get_analysis_task(a.entity_id.as_str())?
                    .ok_or_else(|| {
                        AppError::NotFound(format!("analysis task {}", a.entity_id.as_str()))
                    })?;
                if task.project_id != a.project_id.as_str() {
                    return Err(AppError::Validation(
                        "analysis task belongs to another project".into(),
                    ));
                }
                if a.payload.is_null() {
                    return Err(AppError::Validation(
                        "payload is required to submit an analysis result".into(),
                    ));
                }
                let confidence = a.confidence.unwrap_or(0.0);
                let observations = ObservationService::new(
                    self.workspace.store(),
                    Box::new(di_application::SystemClock),
                );
                let obs = observations.record_observation(
                    task.entity_id.as_str(),
                    task.entity_kind,
                    "mcp-provider",
                    a.capability.as_str(),
                    &a.source_ref,
                    a.payload,
                    confidence,
                )?;
                Ok(
                    json!({"id": obs.id, "entity_id": obs.entity_id, "entity_kind": obs.entity_kind.as_str(),
                    "provider": obs.provider, "model": obs.model, "source_ref": obs.source_ref,
                    "payload": obs.payload, "confidence": obs.confidence, "status": obs.status.as_str(),
                    "version": obs.version, "created_at": obs.created_at, "updated_at": obs.updated_at}),
                )
            }
            "observation.verify" => {
                let a: dto::VerifyArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                if caller.subject_type != SubjectType::HumanUser {
                    return Err(AppError::Forbidden(
                        "only a human user may verify observations".into(),
                    ));
                }
                if a.verifier != caller.subject_id {
                    return Err(AppError::Forbidden(
                        "verifier must match authenticated caller".into(),
                    ));
                }
                let svc = ObservationService::new(
                    self.workspace.store(),
                    Box::new(di_application::SystemClock),
                );
                let event = match a.decision.as_str() {
                    "verify" => svc.verify(
                        a.observation_id.as_str(),
                        SubjectType::HumanUser,
                        &a.verifier,
                        Some(a.rationale),
                    )?,
                    "reject" => svc.reject(
                        a.observation_id.as_str(),
                        SubjectType::HumanUser,
                        &a.verifier,
                        Some(a.rationale),
                    )?,
                    other => return Err(AppError::Validation(format!("unknown decision {other}"))),
                };
                let action = match event.action {
                    di_domain::VerificationAction::Verify => "verify",
                    di_domain::VerificationAction::Reject => "reject",
                };
                Ok(
                    json!({"id": event.id, "observation_id": event.observation_id, "action": action,
                    "actor_type": event.actor_type.as_str(), "actor_id": event.actor_id, "note": event.note, "created_at": event.created_at}),
                )
            }
            "decision.save" => {
                let a: dto::DecisionArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let now = Utc::now().to_rfc3339();
                let id = Self::now_id("dec");
                let conn = self.workspace.store().conn();
                let exists: Option<String> = conn
                    .query_row(
                        "SELECT id FROM projects WHERE id = ?1",
                        params![a.project_id.as_str()],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(Self::storage)?;
                if exists.is_none() {
                    return Err(AppError::NotFound(format!(
                        "project {}",
                        a.project_id.as_str()
                    )));
                }
                conn.execute(
                    "INSERT INTO design_decisions(id, project_id, title, decision, rationale, alternatives_json, confidence, status, version, created_at, updated_at)
                     VALUES (?1,?2,?3,?4,?5,'[]',NULL,'proposed',1,?6,?6)",
                    params![id, a.project_id.as_str(), a.title, a.decision, a.rationale, now],
                ).map_err(Self::storage)?;
                Ok(
                    json!({"id": id, "project_id": a.project_id.as_str(), "title": a.title, "decision": a.decision, "rationale": a.rationale, "status": "proposed", "version": 1, "created_at": now}),
                )
            }
            "reference.lock" => {
                let a: dto::LockArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let kind = EntityKind::parse("asset").map_err(AppError::from)?;
                let service = ResearchBoardService::new(
                    self.workspace.store(),
                    Box::new(di_application::SystemClock),
                );
                let lock = service.lock_reference(ReferenceLockRequest {
                    project_id: a.project_id.as_str().to_string(),
                    entity_type: kind,
                    entity_id: a.entity_id.as_str().to_string(),
                    purpose: a.purpose,
                    policy_snapshot_id: a.policy_snapshot_id.as_str().to_string(),
                    evidence_ids: a
                        .evidence_ids
                        .iter()
                        .map(|i| i.as_str().to_string())
                        .collect(),
                    locked_by: caller.subject_id.clone(),
                })?;
                serde_json::to_value(lock).map_err(Self::storage)
            }
            "review.list" => {
                let a: dto::EvidenceArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let conn = self.workspace.store().conn();
                let mut stmt = conn.prepare(
                    "SELECT id, project_id, title, original_feedback, agent_interpretation, acceptance_criteria_json, status, penpot_page_ref, penpot_node_ref, created_at, updated_at
                     FROM review_issues WHERE project_id = ?1 ORDER BY created_at DESC LIMIT 500"
                ).map_err(Self::storage)?;
                let rows = stmt.query_map(params![a.project_id.as_str()], |r| Ok(json!({
                    "id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?,
                    "title": r.get::<_, String>(2)?, "original_feedback": r.get::<_, String>(3)?,
                    "agent_interpretation": r.get::<_, Option<String>>(4)?,
                    "acceptance_criteria": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or(Value::Null),
                    "status": r.get::<_, String>(6)?,
                    "penpot_page_ref": r.get::<_, Option<String>>(7)?,
                    "penpot_node_ref": r.get::<_, Option<String>>(8)?,
                    "created_at": r.get::<_, String>(9)?, "updated_at": r.get::<_, String>(10)?
                }))).map_err(Self::storage)?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r.map_err(Self::storage)?);
                }
                Ok(Value::Array(out))
            }
            "review.create" => {
                let a: dto::ReviewIssueArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                if a.title.trim().is_empty() || a.original_feedback.trim().is_empty() {
                    return Err(AppError::Validation(
                        "title and original_feedback are required".into(),
                    ));
                }
                let now = Utc::now().to_rfc3339();
                let id = Self::now_id("rev");
                let criteria =
                    serde_json::to_string(&a.acceptance_criteria).map_err(Self::storage)?;
                let conn = self.workspace.store().conn();
                let exists: Option<String> = conn
                    .query_row(
                        "SELECT id FROM projects WHERE id = ?1",
                        params![a.project_id.as_str()],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(Self::storage)?;
                if exists.is_none() {
                    return Err(AppError::NotFound(format!(
                        "project {}",
                        a.project_id.as_str()
                    )));
                }
                conn.execute(
                    "INSERT INTO review_issues(id, project_id, title, original_feedback, acceptance_criteria_json, status, created_at, updated_at)
                     VALUES (?1,?2,?3,?4,?5,'open',?6,?6)",
                    params![id, a.project_id.as_str(), a.title, a.original_feedback, criteria, now],
                ).map_err(Self::storage)?;
                Ok(
                    json!({"id": id, "project_id": a.project_id.as_str(), "title": a.title, "status": "open", "acceptance_criteria": a.acceptance_criteria, "created_at": now}),
                )
            }
            "workflow.get_checkpoint" => {
                let a: dto::CheckpointArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                self.workflow_get(a.run_id.as_str(), a.project_id.as_str())
            }
            "workflow.update_checkpoint" => {
                let a: dto::CheckpointArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let now = Utc::now().to_rfc3339();
                let checkpoint = serde_json::to_string(&a.checkpoint).map_err(Self::storage)?;
                let conn = self.workspace.store().conn();
                let changed = conn.execute(
                    "UPDATE workflow_runs SET checkpoint_json = ?1, context_version = context_version + 1, updated_at = ?2
                     WHERE id = ?3 AND project_id = ?4 AND context_version = ?5",
                    params![checkpoint, now, a.run_id.as_str(), a.project_id.as_str(), a.expected_version],
                ).map_err(Self::storage)?;
                if changed == 0 {
                    let exists: Option<String> = conn
                        .query_row(
                            "SELECT id FROM workflow_runs WHERE id = ?1 AND project_id = ?2",
                            params![a.run_id.as_str(), a.project_id.as_str()],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(Self::storage)?;
                    if exists.is_none() {
                        return Err(AppError::NotFound(format!(
                            "workflow run {}",
                            a.run_id.as_str()
                        )));
                    }
                    return Err(AppError::Conflict("checkpoint version conflict".into()));
                }
                drop(conn);
                self.workflow_get(a.run_id.as_str(), a.project_id.as_str())
            }
            "handoff.get" => {
                let a: dto::HandoffArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let conn = self.workspace.store().conn();
                let manifest: Option<String> = conn
                    .query_row(
                        "SELECT manifest_json FROM handoffs WHERE project_id = ?1 AND version = ?2",
                        params![a.project_id.as_str(), a.version],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(Self::storage)?;
                let manifest = manifest
                    .ok_or_else(|| AppError::NotFound(format!("handoff version {}", a.version)))?;
                serde_json::from_str(&manifest)
                    .map_err(|e| AppError::Storage(format!("stored handoff manifest: {e}")))
            }
            "handoff.export" => {
                let a: dto::ExportHandoffArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let rt = self.handoff.as_ref().ok_or_else(|| {
                    AppError::Validation("handoff runtime is not configured".into())
                })?;
                let asset_store = di_asset_store::AssetStore::open(
                    &rt.asset_root,
                    di_asset_store::StoreConfig::new(&rt.asset_namespace),
                )
                .map_err(|e| AppError::Storage(e.to_string()))?;
                let exporter = di_handoff::HandoffExporter {
                    bundle_root: rt.bundle_root.clone(),
                    asset_store: &asset_store,
                    asset_namespace: rt.asset_namespace.clone(),
                };
                let req = di_handoff::ExportRequest {
                    project_id: a.project_id.as_str().to_string(),
                    handoff_id: Self::now_id("ho"),
                    baseline_id: a.baseline_id.as_str().to_string(),
                    version: di_handoff::VersionPolicy::Next,
                    created_by: caller.subject_id.clone(),
                    now: Utc::now(),
                };
                let conn = self.workspace.store().conn();
                let outcome = exporter
                    .export(&conn, &self.workspace.store(), &req)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                Ok(json!({
                    "manifest": outcome.manifest, "manifest_hash": outcome.manifest_hash,
                    "version": outcome.version, "bundle_sha256": outcome.bundle_sha256,
                    "bundle_bytes": outcome.bundle_bytes,
                    "bundle_path": outcome.bundle_path.file_name().and_then(|n| n.to_str())
                }))
            }
            "import.declare" => {
                let a: dto::ImportArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let _: ProjectId = ProjectId::parse(a.project_id.as_str())?;
                let manifest = a
                    .manifest
                    .as_object()
                    .ok_or_else(|| AppError::Validation("manifest must be an object".into()))?;
                let entries = manifest
                    .get("files")
                    .and_then(|v| v.as_array())
                    .ok_or_else(|| AppError::Validation("import manifest requires files".into()))?;
                let mut files = Vec::with_capacity(entries.len());
                for entry in entries {
                    let obj = entry.as_object().ok_or_else(|| {
                        AppError::Validation("manifest file must be an object".into())
                    })?;
                    let s = |k: &str| {
                        obj.get(k).and_then(|v| v.as_str()).ok_or_else(|| {
                            AppError::Validation(format!("manifest file requires {k}"))
                        })
                    };
                    let flags = OperationFlags {
                        can_display: obj
                            .get("can_display")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        can_analyze_transiently: obj
                            .get("can_analyze_transiently")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        can_store_metadata: obj
                            .get("can_store_metadata")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        can_persist_binary: obj
                            .get("can_persist_binary")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        can_cache: obj
                            .get("can_cache")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        can_index_text: obj
                            .get("can_index_text")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        can_store_derived_summary: obj
                            .get("can_store_derived_summary")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        can_embed: obj
                            .get("can_embed")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        can_export: obj
                            .get("can_export")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        requires_attribution: obj
                            .get("requires_attribution")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true),
                        retention_ttl_seconds: obj
                            .get("retention_ttl_seconds")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(0),
                    };
                    files.push(ImportFileInput {
                        path: s("path")?.to_string(),
                        sha256: Sha256Digest::parse(s("sha256")?)?,
                        size_bytes: obj.get("size_bytes").and_then(|v| v.as_u64()).ok_or_else(
                            || AppError::Validation("manifest file requires size_bytes".into()),
                        )?,
                        rights: OriginKind::parse(s("rights")?)?,
                        permissions: flags,
                        evidence: s("evidence")?.to_string(),
                    });
                }
                let mode = manifest
                    .get("import_mode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("copy");
                let stage = manifest
                    .get("stage_dir")
                    .and_then(|v| v.as_str())
                    .map(std::path::PathBuf::from);
                let batch = self.workspace.declare_import(mode, files, stage)?;
                Ok(
                    json!({"id": batch.id, "import_mode": batch.import_mode, "status": batch.status.as_str(),
                    "processed_files": batch.processed_files, "total_files": batch.total_files,
                    "error": batch.error, "attempt": batch.attempt}),
                )
            }
            u if u.starts_with("penpot.") => self.execute_penpot(use_case, caller, args),
            other => Err(AppError::Validation(format!("unmapped use case {other}"))),
        }
    }
}

impl WorkbenchToolExecutor {
    fn execute_penpot(
        &self,
        use_case: &str,
        caller: &Caller,
        args: Value,
    ) -> Result<Value, AppError> {
        match use_case {
            "penpot.sessions.list" => {
                let _: dto::EmptyArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let sessions: Vec<Value> = match self.effective_penpot()? {
                    Some(rt) => vec![json!({
                        "session_ref": rt.session_ref().redacted(),
                        "file_ref": rt.file_ref,
                        "available": true
                    })],
                    None => Vec::new(),
                };
                Ok(json!({"sessions": sessions}))
            }
            "penpot.sessions.select" => {
                let a: dto::SessionArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let rt = self.penpot()?;
                let expected = rt.session_ref().redacted();
                if a.session_ref != rt.session_id && a.session_ref != expected {
                    return Err(AppError::NotFound(format!("session {}", a.session_ref)));
                }
                Ok(json!({"selected": true, "session_ref": expected, "file_ref": rt.file_ref}))
            }
            "penpot.capabilities.get" => {
                let a: dto::SessionArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let rt = self.penpot()?;
                if a.session_ref != rt.session_id && a.session_ref != rt.session_ref().redacted() {
                    return Err(AppError::NotFound(format!("session {}", a.session_ref)));
                }
                let gateway = rt.gateway()?;
                let m = gateway.matrix();
                let caps: Vec<Value> = m
                    .capabilities
                    .iter()
                    .map(|c| {
                        let status = match c.status {
                            di_penpot::capability::CapabilityStatus::Supported => "supported",
                            di_penpot::capability::CapabilityStatus::Partial => "partial",
                            di_penpot::capability::CapabilityStatus::Unsupported => "unsupported",
                        };
                        json!({"name": c.name, "status": status, "tool": c.tool,
                           "verified_version": c.verified_version, "degradation": c.degradation})
                    })
                    .collect();
                Ok(
                    json!({"penpot_version": m.penpot_version, "session_ref": rt.session_ref().redacted(), "capabilities": caps}),
                )
            }
            "penpot.file.inspect" => {
                let a: dto::InspectFileArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let rt = self.penpot()?;
                if a.session_ref != rt.session_id && a.session_ref != rt.session_ref().redacted() {
                    return Err(AppError::NotFound(format!("session {}", a.session_ref)));
                }
                if let Some(file) = &a.file_ref {
                    if file != &rt.file_ref {
                        return Err(AppError::Forbidden(
                            "file_ref is outside the selected session".into(),
                        ));
                    }
                }
                let gateway = rt.gateway()?;
                let snapshot = gateway
                    .inspect_page(rt.page_name.as_deref())
                    .map_err(|e| AppError::Provider(format!("PENPOT_INSPECT_FAILED: {e}")))?;
                Ok(json!({
                    "session_ref": rt.session_ref().redacted(), "file_ref": rt.file_ref,
                    "page": snapshot.page_name, "snapshot_hash": snapshot.snapshot_hash,
                    "shape_count": snapshot.shapes.len(), "shapes": snapshot.shapes
                }))
            }
            "penpot.page.inspect" => {
                let a: dto::InspectPageArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let rt = self.penpot()?;
                if a.session_ref != rt.session_id && a.session_ref != rt.session_ref().redacted() {
                    return Err(AppError::NotFound(format!("session {}", a.session_ref)));
                }
                if a.page_ref.trim().is_empty() {
                    return Err(AppError::Validation("page_ref is required".into()));
                }
                let gateway = rt.gateway()?;
                let snapshot = gateway
                    .inspect_page(Some(&a.page_ref))
                    .map_err(|e| AppError::Provider(format!("PENPOT_INSPECT_FAILED: {e}")))?;
                Ok(json!({
                    "session_ref": rt.session_ref().redacted(), "file_ref": rt.file_ref,
                    "page": snapshot.page_name, "snapshot_hash": snapshot.snapshot_hash,
                    "shape_count": snapshot.shapes.len(), "shapes": snapshot.shapes
                }))
            }
            "penpot.design_system.get" => {
                let a: dto::DesignSystemArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let rt = self.penpot()?;
                if a.session_ref != rt.session_id && a.session_ref != rt.session_ref().redacted() {
                    return Err(AppError::NotFound(format!("session {}", a.session_ref)));
                }
                let gateway = rt.gateway()?;
                let page = a.page_ref.as_deref().or(rt.page_name.as_deref());
                let snapshot = gateway
                    .inspect_page(page)
                    .map_err(|e| AppError::Provider(format!("PENPOT_INSPECT_FAILED: {e}")))?;
                let shapes = serde_json::to_value(&snapshot.shapes).map_err(Self::storage)?;
                let mut colors = std::collections::BTreeSet::new();
                let mut fonts = std::collections::BTreeSet::new();
                let mut radii = std::collections::BTreeSet::new();
                if let Some(items) = shapes.as_array() {
                    for s in items {
                        for key in ["fills", "strokes"] {
                            if let Some(list) = s.get(key).and_then(|v| v.as_array()) {
                                for c in list {
                                    for ck in ["fillColor", "strokeColor"] {
                                        if let Some(v) = c.get(ck).and_then(|v| v.as_str()) {
                                            colors.insert(v.to_string());
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(v) = s.get("font_family").and_then(|v| v.as_str()) {
                            fonts.insert(v.to_string());
                        }
                        for rk in ["radius", "borderRadius"] {
                            if let Some(v) = s.get(rk).and_then(|v| v.as_f64()) {
                                radii.insert(v.to_string());
                            }
                        }
                    }
                }
                Ok(json!({
                    "page": snapshot.page_name, "snapshot_hash": snapshot.snapshot_hash,
                    "colors": colors.into_iter().collect::<Vec<_>>(),
                    "fonts": fonts.into_iter().collect::<Vec<_>>(),
                    "radii": radii.into_iter().collect::<Vec<_>>()
                }))
            }
            "penpot.preview.export" => {
                let a: dto::ExportPreviewArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                if a.format != "png" {
                    return Err(AppError::Validation(
                        "only png preview export is supported".into(),
                    ));
                }
                if a.target_ref.trim().is_empty() {
                    return Err(AppError::Validation("target_ref is required".into()));
                }
                let rt = self.penpot()?;
                if a.session_ref != rt.session_id && a.session_ref != rt.session_ref().redacted() {
                    return Err(AppError::NotFound(format!("session {}", a.session_ref)));
                }
                let mut bridge = ScriptBridge::new(rt.bridge_argv.clone(), rt.file_ref.clone());
                bridge.timeout_ms = rt.timeout_ms.max(1);
                let result = bridge
                    .export_shape(&a.target_ref)
                    .map_err(|e| AppError::Provider(format!("PENPOT_EXPORT_FAILED: {e}")))?;
                Ok(json!({
                    "session_ref": rt.session_ref().redacted(), "file_ref": rt.file_ref,
                    "target_ref": a.target_ref, "format": "png",
                    "sha256": result.get("sha256"), "bytes": result.get("bytes")
                }))
            }
            "penpot.changeset.create" => {
                let a: dto::CreateChangeSetArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let rt = self.penpot()?;
                let project_id = a
                    .input
                    .get("project_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| AppError::Validation("input.project_id is required".into()))?;
                let penpot_link_id = a
                    .input
                    .get("penpot_link_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("pl-mcp");
                let _: ProjectId = ProjectId::parse(project_id)?;
                let exists: Option<String> = self
                    .workspace
                    .store()
                    .conn()
                    .query_row(
                        "SELECT id FROM projects WHERE id = ?1",
                        params![project_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(Self::storage)?;
                if exists.is_none() {
                    return Err(AppError::NotFound(format!("project {project_id}")));
                }
                let ir_value =
                    a.input.get("design_ir").cloned().ok_or_else(|| {
                        AppError::Validation("input.design_ir is required".into())
                    })?;
                let ir: di_design_ir::DesignIrDocument = serde_json::from_value(ir_value)
                    .map_err(|e| AppError::Validation(format!("invalid design_ir: {e}")))?;
                let base: Snapshot = match a.input.get("base_snapshot") {
                    Some(v) if !v.is_null() => serde_json::from_value(v.clone())
                        .map_err(|e| AppError::Validation(format!("invalid base_snapshot: {e}")))?,
                    _ => {
                        let gateway = rt.gateway()?;
                        gateway.inspect_page(rt.page_name.as_deref()).map_err(|e| {
                            AppError::Provider(format!("PENPOT_INSPECT_FAILED: {e}"))
                        })?
                    }
                };
                let mut ownership = std::collections::HashMap::<String, Ownership>::new();
                if let Some(map) = a.input.get("ownership").and_then(|v| v.as_object()) {
                    for (k, v) in map {
                        let kind = match v.as_str() {
                            Some("engine") | Some("engine_managed") => Ownership::Engine,
                            Some("human_managed") | Some("human") => Ownership::HumanManaged,
                            _ => {
                                return Err(AppError::Validation(format!(
                                    "invalid ownership for {k}"
                                )));
                            }
                        };
                        ownership.insert(k.clone(), kind);
                    }
                }
                let owner = |node: &str| {
                    ownership
                        .get(node)
                        .cloned()
                        .unwrap_or(Ownership::HumanManaged)
                };
                let now = Utc::now();
                let id = a
                    .idempotency_key
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| Self::now_id("chg"));
                let conn = self.workspace.store().conn();
                conn.execute(
                    "INSERT INTO penpot_links(id, project_id, file_ref, session_ref_redacted, connection_status, created_at, updated_at)
                     VALUES (?1,?2,?3,?4,'connected',?5,?5)
                     ON CONFLICT(id) DO UPDATE SET connection_status='connected', updated_at=excluded.updated_at
                     WHERE penpot_links.project_id = excluded.project_id AND penpot_links.file_ref = excluded.file_ref",
                    params![penpot_link_id, project_id, rt.file_ref, rt.session_ref().redacted(), now.to_rfc3339()],
                ).map_err(Self::storage)?;
                let link_ok: Option<String> = conn.query_row(
                    "SELECT id FROM penpot_links WHERE id = ?1 AND project_id = ?2 AND file_ref = ?3",
                    params![penpot_link_id, project_id, rt.file_ref], |r| r.get(0),
                ).optional().map_err(Self::storage)?;
                if link_ok.is_none() {
                    return Err(AppError::Conflict(
                        "penpot link belongs to another project or file".into(),
                    ));
                }
                let output = changeset::compile(CompileRequest {
                    id: id.clone(),
                    project_id: project_id.to_string(),
                    penpot_link_id: penpot_link_id.to_string(),
                    session_ref: rt.session_ref().redacted(),
                    file_ref: rt.file_ref.clone(),
                    created_at: now,
                    base: &base,
                    ir: &ir,
                    ownership: &owner,
                });
                apply::save(&conn, &output.change_set).map_err(|e| Self::apply_error(e))?;
                Ok(json!({
                    "change_set": output.change_set,
                    "unsupported": output.unsupported,
                    "withheld": output.withheld,
                    "base_shape_count": base.shapes.len(),
                    "operation_count": output.change_set.operations.len()
                }))
            }
            "penpot.changeset.get" => {
                let a: dto::ChangeSetArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let conn = self.workspace.store().conn();
                let cs = apply::load(&conn, &a.changeset_id).map_err(|e| Self::apply_error(e))?;
                serde_json::to_value(cs).map_err(Self::storage)
            }
            "penpot.changeset.approve" => {
                let a: dto::ApproveChangeSetArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                if caller.subject_type != SubjectType::HumanUser {
                    return Err(AppError::Forbidden(
                        "only a human user may approve a Penpot change set".into(),
                    ));
                }
                let approver = a
                    .approval_context
                    .get("approver")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        AppError::Validation("approval_context.approver is required".into())
                    })?;
                if approver != caller.subject_id {
                    return Err(AppError::Forbidden(
                        "approver must match authenticated human caller".into(),
                    ));
                }
                let confirmed = a
                    .approval_context
                    .get("confirmed")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if !confirmed {
                    return Err(AppError::Validation(
                        "approval_context.confirmed must be true".into(),
                    ));
                }
                let conn = self.workspace.store().conn();
                let cs = apply::approve(&conn, &a.changeset_id, approver, Utc::now())
                    .map_err(|e| Self::apply_error(e))?;
                serde_json::to_value(cs).map_err(Self::storage)
            }
            "penpot.changeset.apply" => {
                let a: dto::ChangeSetArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let rt = self.penpot()?;
                let gateway = rt.gateway()?;
                let conn = self.workspace.store().conn();
                let report =
                    apply::apply(&conn, &gateway, &a.changeset_id, rt.page_name.as_deref())
                        .map_err(|e| Self::apply_error(e))?;
                serde_json::to_value(report).map_err(Self::storage)
            }
            "penpot.changeset.verify" => {
                let a: dto::ChangeSetArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let rt = self.penpot()?;
                let gateway = rt.gateway()?;
                let conn = self.workspace.store().conn();
                let report =
                    apply::verify(&conn, &gateway, &a.changeset_id, rt.page_name.as_deref())
                        .map_err(|e| Self::apply_error(e))?;
                serde_json::to_value(report).map_err(Self::storage)
            }
            "penpot.review_context.get" => {
                let a: dto::ReviewContextArgs = serde_json::from_value(args)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                let conn = self.workspace.store().conn();
                let issue: Option<Value> = conn.query_row(
                    "SELECT id, project_id, title, original_feedback, acceptance_criteria_json, status, penpot_page_ref, penpot_node_ref, created_at, updated_at
                     FROM review_issues WHERE id = ?1 AND project_id = ?2",
                    params![a.review_issue_id.as_str(), a.project_id.as_str()],
                    |r| Ok(json!({
                        "id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?,
                        "title": r.get::<_, String>(2)?, "original_feedback": r.get::<_, String>(3)?,
                        "acceptance_criteria": serde_json::from_str::<Value>(&r.get::<_, String>(4)?).unwrap_or(Value::Null),
                        "status": r.get::<_, String>(5)?, "penpot_page_ref": r.get::<_, Option<String>>(6)?,
                        "penpot_node_ref": r.get::<_, Option<String>>(7)?, "created_at": r.get::<_, String>(8)?,
                        "updated_at": r.get::<_, String>(9)?
                    })),
                ).optional().map_err(Self::storage)?;
                let issue = issue.ok_or_else(|| {
                    AppError::NotFound(format!("review issue {}", a.review_issue_id.as_str()))
                })?;
                let mut stmt = conn.prepare(
                    "SELECT cs.id, cs.status, cs.impact_summary, cs.created_at, cs.approved_at, cs.applied_at, cs.verified_at
                     FROM change_sets cs JOIN penpot_links pl ON pl.id = cs.penpot_link_id
                     WHERE pl.project_id = ?1 ORDER BY cs.created_at DESC LIMIT 20"
                ).map_err(Self::storage)?;
                let rows = stmt.query_map(params![a.project_id.as_str()], |r| Ok(json!({
                    "id": r.get::<_, String>(0)?, "status": r.get::<_, String>(1)?,
                    "impact_summary": r.get::<_, String>(2)?, "created_at": r.get::<_, String>(3)?,
                    "approved_at": r.get::<_, Option<String>>(4)?, "applied_at": r.get::<_, Option<String>>(5)?,
                    "verified_at": r.get::<_, Option<String>>(6)?
                }))).map_err(Self::storage)?;
                let mut changesets = Vec::new();
                for r in rows {
                    changesets.push(r.map_err(Self::storage)?);
                }
                let session = self.effective_penpot()?.as_ref().map(|rt| json!({
                    "session_ref": rt.session_ref().redacted(), "file_ref": rt.file_ref, "page": rt.page_name
                }));
                Ok(json!({"issue": issue, "changesets": changesets, "session": session}))
            }
            other => Err(AppError::Validation(format!(
                "unmapped Penpot use case {other}"
            ))),
        }
    }
    fn apply_error(e: ApplyError) -> AppError {
        match e {
            ApplyError::NotFound(d) => AppError::NotFound(d),
            ApplyError::NotApproved(d) | ApplyError::ApprovalInvalid(d) => AppError::Forbidden(d),
            ApplyError::BaseChanged(d) => AppError::Conflict(d),
            ApplyError::NeedsReconciliation(d) => AppError::Conflict(d),
            ApplyError::TransactionOpen => AppError::Conflict("transaction open".into()),
            ApplyError::Remote(d) => AppError::Provider(d),
            ApplyError::Storage(d) => AppError::Storage(d),
        }
    }
}
