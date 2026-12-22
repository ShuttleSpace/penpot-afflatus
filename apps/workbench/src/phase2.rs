//! Phase 2 workspace composition: project, import, library and curation adapters.
use di_application::phase2::{
    ImportBatch, ImportDisposition, ImportFileInput, ImportService, KnowledgeService,
    ProjectService,
};
use di_application::phase4::{DirectionService, TokenService};
use di_application::{AppError, SystemClock};
use di_domain::{
    DesignBrief, EntityKind, OperationFlags, OriginKind, Project, ProjectId, ReferenceRecord,
    Sha256Digest, SubjectType,
};
use di_retrieval::{LibraryDetail, LibraryPage, LibraryQuery, LibrarySort};
use di_storage::SqliteStore;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Workspace {
    store: SqliteStore,
}

impl Workspace {
    pub fn open(path: &Path, migrations_dir: &Path) -> Result<Self, AppError> {
        let store = SqliteStore::open(path, migrations_dir)
            .map_err(|e| AppError::Storage(e.to_string()))?;
        Ok(Self { store })
    }

    pub fn in_memory(migrations_dir: &Path) -> Result<Self, AppError> {
        let store = SqliteStore::open_in_memory(migrations_dir)
            .map_err(|e| AppError::Storage(e.to_string()))?;
        Ok(Self { store })
    }

    pub fn store(&self) -> &SqliteStore {
        &self.store
    }

    fn projects(&self) -> ProjectService<&SqliteStore> {
        ProjectService::new(&self.store, Box::new(SystemClock))
    }

    fn imports(&self) -> ImportService<&SqliteStore> {
        ImportService::new(&self.store, Box::new(SystemClock))
    }

    fn knowledge(&self) -> KnowledgeService<&SqliteStore> {
        KnowledgeService::new(&self.store, Box::new(SystemClock))
    }

    pub fn directions(&self) -> DirectionService<&SqliteStore> {
        DirectionService::new(&self.store, Box::new(SystemClock))
    }

    pub fn tokens(&self) -> TokenService<&SqliteStore> {
        TokenService::new(&self.store)
    }

    pub fn create_project(&self, name: &str) -> Result<Project, AppError> {
        self.projects().create_project(name)
    }

    pub fn list_projects(&self) -> Result<Vec<Project>, AppError> {
        self.projects().list_projects()
    }

    pub fn get_project(&self, id: &ProjectId) -> Result<Project, AppError> {
        self.projects().get_project(id)
    }

    pub fn get_brief(&self, id: &ProjectId) -> Result<Option<DesignBrief>, AppError> {
        self.projects().get_brief(id)
    }

    pub fn rename_project(
        &self,
        id: &ProjectId,
        name: &str,
        expected_version: u32,
    ) -> Result<Project, AppError> {
        self.projects().rename_project(id, name, expected_version)
    }

    pub fn archive_project(
        &self,
        id: &ProjectId,
        expected_version: u32,
    ) -> Result<Project, AppError> {
        self.projects().archive_project(id, expected_version)
    }

    pub fn restore_project(
        &self,
        id: &ProjectId,
        expected_version: u32,
    ) -> Result<Project, AppError> {
        self.projects().restore_project(id, expected_version)
    }

    pub fn workspace(&self, id: &ProjectId) -> Result<(Project, Option<DesignBrief>), AppError> {
        self.projects().workspace(id)
    }

    pub fn save_brief(
        &self,
        project_id: &ProjectId,
        actor_id: &str,
        facts: Vec<String>,
        assumptions: Vec<String>,
        unknowns: Vec<String>,
        expected_version: Option<u32>,
    ) -> Result<DesignBrief, AppError> {
        self.projects().save_brief(
            project_id,
            actor_id,
            facts,
            assumptions,
            unknowns,
            expected_version,
        )
    }

    pub fn confirm_penpot_write(
        &self,
        actor_id: &str,
        human_confirmed: bool,
    ) -> Result<(), AppError> {
        self.projects()
            .authorize_penpot_write(SubjectType::HumanUser, actor_id, human_confirmed)
    }

    pub fn declare_import(
        &self,
        mode: &str,
        files: Vec<ImportFileInput>,
        stage_dir: Option<PathBuf>,
    ) -> Result<ImportBatch, AppError> {
        self.imports().declare_import(mode, files, stage_dir)
    }

    pub fn import_batch(&self, id: &str) -> Result<ImportBatch, AppError> {
        self.imports().get(id)
    }

    /// UI transition: queued -> running -> completed.
    pub fn run_import(&self, id: &str) -> Result<ImportBatch, AppError> {
        self.imports().mark_running(id)?;
        self.imports().complete(id)
    }

    pub fn fail_import(&self, id: &str, message: &str) -> Result<ImportBatch, AppError> {
        self.imports().fail(id, message)
    }

    pub fn retry_import(&self, id: &str) -> Result<ImportBatch, AppError> {
        self.imports().retry_failed(id)
    }

    /// UI cancel: only unfinished batches; cleans staging dir once.
    pub fn cancel_import(&self, id: &str) -> Result<ImportBatch, AppError> {
        self.imports().cancel(id)
    }

    /// Called when the UI restores after a restart; running batches become queued again.
    pub fn restore_imports_after_restart(&self) -> Result<Vec<ImportBatch>, AppError> {
        self.imports().recover_after_restart()
    }

    pub fn library_search(
        &self,
        query: &LibraryQuery,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<LibraryPage, AppError> {
        di_retrieval::search(&self.store, query, cursor, limit)
    }

    pub fn library_detail(
        &self,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<LibraryDetail, AppError> {
        di_retrieval::detail(&self.store, entity_type, entity_id)
    }

    /// Review queue for the desktop workbench. Project id is validated before querying.
    pub fn list_review_issues(
        &self,
        project_id: &ProjectId,
    ) -> Result<Vec<serde_json::Value>, AppError> {
        use rusqlite::OptionalExtension;
        let conn = self.store.conn();
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM projects WHERE id = ?1",
                rusqlite::params![project_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        if exists.is_none() {
            return Err(AppError::NotFound(format!(
                "project {}",
                project_id.as_str()
            )));
        }
        let mut stmt = conn.prepare(
            "SELECT id, title, original_feedback, acceptance_criteria_json, status, created_at, updated_at
             FROM review_issues WHERE project_id = ?1 ORDER BY created_at DESC LIMIT 200",
        ).map_err(|e| AppError::Storage(e.to_string()))?;
        let rows = stmt.query_map(rusqlite::params![project_id.as_str()], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?,
                "original_feedback": r.get::<_, String>(2)?,
                "acceptance_criteria": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(3)?).unwrap_or(serde_json::Value::Null),
                "status": r.get::<_, String>(4)?, "created_at": r.get::<_, String>(5)?, "updated_at": r.get::<_, String>(6)?
            }))
        }).map_err(|e| AppError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| AppError::Storage(e.to_string()))?);
        }
        Ok(out)
    }

    /// Analysis tasks, observations and design decisions visible for one project.
    pub fn list_project_activity(
        &self,
        project_id: &ProjectId,
    ) -> Result<serde_json::Value, AppError> {
        use rusqlite::OptionalExtension;
        let conn = self.store.conn();
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM projects WHERE id = ?1",
                rusqlite::params![project_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        if exists.is_none() {
            return Err(AppError::NotFound(format!(
                "project {}",
                project_id.as_str()
            )));
        }
        let mut task_stmt = conn.prepare(
            "SELECT id, project_id, entity_id, entity_kind, asset_id, capability, status, attempts, max_attempts,
                    idempotency_key, input_ref, source_ref, policy_snapshot_id, metadata_json, error, created_at, updated_at
             FROM analysis_tasks WHERE project_id = ?1 ORDER BY created_at DESC LIMIT 200",
        ).map_err(|e| AppError::Storage(e.to_string()))?;
        let tasks = task_stmt
            .query_map(rusqlite::params![project_id.as_str()], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?,
                    "entity_id": r.get::<_, String>(2)?, "entity_kind": r.get::<_, String>(3)?,
                    "asset_id": r.get::<_, Option<String>>(4)?, "capability": r.get::<_, String>(5)?,
                    "status": r.get::<_, String>(6)?, "attempts": r.get::<_, u32>(7)?,
                    "max_attempts": r.get::<_, u32>(8)?, "idempotency_key": r.get::<_, String>(9)?,
                    "input_ref": r.get::<_, String>(10)?, "source_ref": r.get::<_, String>(11)?,
                    "policy_snapshot_id": r.get::<_, String>(12)?,
                    "metadata": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(13)?).unwrap_or(serde_json::Value::Null),
                    "error": r.get::<_, Option<String>>(14)?,
                    "created_at": r.get::<_, String>(15)?, "updated_at": r.get::<_, String>(16)?
                }))
            })
            .map_err(|e| AppError::Storage(e.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let mut obs_stmt = conn.prepare(
            "SELECT o.id, o.entity_id, o.entity_kind, o.provider, o.model, o.source_ref, o.payload_json,
                    o.confidence, o.status, o.version, o.created_at, o.updated_at
             FROM observations o
             WHERE o.entity_id IN (SELECT entity_id FROM analysis_tasks WHERE project_id = ?1)
             ORDER BY o.created_at DESC LIMIT 200",
        ).map_err(|e| AppError::Storage(e.to_string()))?;
        let observations = obs_stmt
            .query_map(rusqlite::params![project_id.as_str()], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?, "entity_id": r.get::<_, String>(1)?,
                    "entity_kind": r.get::<_, String>(2)?, "provider": r.get::<_, String>(3)?,
                    "model": r.get::<_, String>(4)?, "source_ref": r.get::<_, String>(5)?,
                    "payload": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(6)?).unwrap_or(serde_json::Value::Null),
                    "confidence": r.get::<_, f64>(7)?, "status": r.get::<_, String>(8)?,
                    "version": r.get::<_, u32>(9)?, "created_at": r.get::<_, String>(10)?,
                    "updated_at": r.get::<_, String>(11)?
                }))
            })
            .map_err(|e| AppError::Storage(e.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let mut decision_stmt = conn
            .prepare(
                "SELECT id, project_id, title, decision, rationale, status, version, created_at
             FROM design_decisions WHERE project_id = ?1 ORDER BY created_at DESC LIMIT 200",
            )
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let decisions = decision_stmt
            .query_map(rusqlite::params![project_id.as_str()], |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?,
                    "title": r.get::<_, String>(2)?, "decision": r.get::<_, String>(3)?,
                    "rationale": r.get::<_, String>(4)?, "status": r.get::<_, String>(5)?,
                    "version": r.get::<_, u32>(6)?, "created_at": r.get::<_, String>(7)?
                }))
            })
            .map_err(|e| AppError::Storage(e.to_string()))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        Ok(
            serde_json::json!({"tasks": tasks, "observations": observations, "decisions": decisions}),
        )
    }

    pub fn create_review_issue(
        &self,
        project_id: &ProjectId,
        title: &str,
        original_feedback: &str,
        acceptance_criteria: Vec<String>,
    ) -> Result<serde_json::Value, AppError> {
        use rusqlite::OptionalExtension;
        if title.trim().is_empty() || original_feedback.trim().is_empty() {
            return Err(AppError::Validation(
                "title and original feedback are required".into(),
            ));
        }
        let now = chrono::Utc::now();
        let id = format!(
            "rev-{}-{}",
            now.timestamp_millis(),
            now.timestamp_subsec_nanos()
        );
        let criteria = serde_json::to_string(&acceptance_criteria)
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let conn = self.store.conn();
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM projects WHERE id = ?1",
                rusqlite::params![project_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| AppError::Storage(e.to_string()))?;
        if exists.is_none() {
            return Err(AppError::NotFound(format!(
                "project {}",
                project_id.as_str()
            )));
        }
        conn.execute(
            "INSERT INTO review_issues(id, project_id, title, original_feedback, acceptance_criteria_json, status, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,'open',?6,?6)",
            rusqlite::params![id, project_id.as_str(), title.trim(), original_feedback.trim(), criteria, now.to_rfc3339()],
        ).map_err(|e| AppError::Storage(e.to_string()))?;
        Ok(
            serde_json::json!({"id": id, "title": title.trim(), "status": "open", "created_at": now.to_rfc3339()}),
        )
    }

    pub fn list_handoffs(
        &self,
        project_id: &ProjectId,
    ) -> Result<Vec<serde_json::Value>, AppError> {
        let conn = self.store.conn();
        let mut stmt = conn.prepare(
            "SELECT version, relative_path, manifest_json, created_at FROM handoffs WHERE project_id = ?1 ORDER BY version DESC LIMIT 100",
        ).map_err(|e| AppError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(rusqlite::params![project_id.as_str()], |r| {
                Ok((
                    r.get::<_, u32>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            let (version, path, manifest, created_at) =
                row.map_err(|e| AppError::Storage(e.to_string()))?;
            let artifact_count = serde_json::from_str::<serde_json::Value>(&manifest)
                .ok()
                .and_then(|v| {
                    v.get("artifacts")
                        .and_then(|a| a.as_array())
                        .map(|a| a.len())
                })
                .unwrap_or(0);
            out.push(
                serde_json::json!({"version": version, "relative_path": path,
                "artifact_count": artifact_count, "created_at": created_at}),
            );
        }
        Ok(out)
    }

    pub fn record_machine_observation(
        &self,
        entity_id: &str,
        kind: EntityKind,
        machine_observation: serde_json::Value,
        confidence: f64,
    ) -> Result<ReferenceRecord, AppError> {
        self.knowledge().record_machine_observation(
            entity_id,
            kind,
            machine_observation,
            confidence,
        )
    }

    pub fn confirm_entity(
        &self,
        entity_id: &str,
        title: &str,
        tags: Vec<String>,
        fields: BTreeMap<String, String>,
        actor_id: &str,
        expected_version: u32,
    ) -> Result<ReferenceRecord, AppError> {
        self.knowledge().confirm_entity(
            entity_id,
            SubjectType::HumanUser,
            actor_id,
            title,
            tags,
            fields,
            expected_version,
        )
    }

    pub fn reject_entity(
        &self,
        entity_id: &str,
        actor_id: &str,
        expected_version: u32,
    ) -> Result<ReferenceRecord, AppError> {
        self.knowledge().reject_entity(
            entity_id,
            SubjectType::HumanUser,
            actor_id,
            expected_version,
        )
    }

    pub fn create_relationship(
        &self,
        source_entity_id: &str,
        target_entity_id: &str,
        relation_type: &str,
        actor_id: &str,
    ) -> Result<di_application::phase2::ReferenceRelationship, AppError> {
        self.knowledge().create_relationship(
            SubjectType::HumanUser,
            actor_id,
            source_entity_id,
            target_entity_id,
            relation_type,
        )
    }

    pub fn delete_relationship(
        &self,
        relationship_id: &str,
        actor_id: &str,
    ) -> Result<di_application::phase2::ReferenceRelationship, AppError> {
        self.knowledge()
            .delete_relationship(relationship_id, SubjectType::HumanUser, actor_id)
    }

    pub fn link_evidence(
        &self,
        entity_id: &str,
        evidence_id: &str,
        actor_id: &str,
    ) -> Result<(), AppError> {
        self.knowledge()
            .link_evidence(entity_id, evidence_id, SubjectType::HumanUser, actor_id)
    }

    pub fn import_flags(index_text: bool) -> OperationFlags {
        OperationFlags {
            can_display: true,
            can_store_metadata: true,
            can_index_text: index_text,
            ..Default::default()
        }
    }

    pub fn import_input(
        path: &str,
        sha: &str,
        rights: OriginKind,
        evidence: &str,
    ) -> ImportFileInput {
        ImportFileInput {
            path: path.to_string(),
            sha256: Sha256Digest::parse(sha).expect("test digest"),
            size_bytes: 1,
            rights,
            permissions: Self::import_flags(true),
            evidence: evidence.to_string(),
        }
    }

    pub fn quarantined_count(batch: &ImportBatch) -> usize {
        batch
            .files
            .iter()
            .filter(|f| f.disposition == ImportDisposition::Quarantined)
            .count()
    }

    pub fn sort_updated_desc() -> LibrarySort {
        LibrarySort::UpdatedDesc
    }
}
