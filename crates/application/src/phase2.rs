//! Phase 2 application services and persistence ports: projects, imports, curation.
use crate::{AppError, AuditEvent, Clock};
use chrono::{DateTime, Utc};
use di_domain::{
    validate_name, ConfirmedFields, DesignBrief, EntityKind, OperationFlags, OriginKind, Project,
    ProjectId, ProjectStatus, ReferenceRecord, Sha256Digest, SubjectType, VerificationStatus,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn next_id(prefix: &str, now: DateTime<Utc>) -> String {
    let n = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{n}", now.timestamp_micros())
}

pub trait ProjectPort: Send + Sync {
    fn insert_project(&self, project: &Project) -> Result<(), AppError>;
    fn get_project(&self, id: &ProjectId) -> Result<Option<Project>, AppError>;
    fn list_projects(&self) -> Result<Vec<Project>, AppError>;
    fn rename_project(
        &self,
        id: &ProjectId,
        new_name: &str,
        expected_version: u32,
        now: DateTime<Utc>,
    ) -> Result<Project, AppError>;
    fn set_project_status(
        &self,
        id: &ProjectId,
        status: ProjectStatus,
        expected_version: u32,
        now: DateTime<Utc>,
    ) -> Result<Project, AppError>;
    fn get_brief(&self, project_id: &ProjectId) -> Result<Option<DesignBrief>, AppError>;
    fn save_brief(
        &self,
        brief: &DesignBrief,
        expected_version: Option<u32>,
    ) -> Result<DesignBrief, AppError>;
}

pub struct ProjectService<S: ProjectPort> {
    store: S,
    clock: Box<dyn Clock>,
}

impl<S: ProjectPort> ProjectService<S> {
    pub fn new(store: S, clock: Box<dyn Clock>) -> Self {
        Self { store, clock }
    }
    pub fn store(&self) -> &S {
        &self.store
    }
    pub fn create_project(&self, name: &str) -> Result<Project, AppError> {
        validate_name(name)?;
        let now = self.clock.now();
        let id = ProjectId::parse(next_id("prj", now))?;
        let project = Project::new(id, name, now)?;
        self.store.insert_project(&project)?;
        Ok(project)
    }
    pub fn get_project(&self, id: &ProjectId) -> Result<Project, AppError> {
        self.store
            .get_project(id)?
            .ok_or_else(|| AppError::NotFound(format!("project {}", id.as_str())))
    }
    pub fn list_projects(&self) -> Result<Vec<Project>, AppError> {
        self.store.list_projects()
    }
    pub fn rename_project(
        &self,
        id: &ProjectId,
        new_name: &str,
        expected_version: u32,
    ) -> Result<Project, AppError> {
        validate_name(new_name)?;
        self.store
            .rename_project(id, new_name, expected_version, self.clock.now())
    }
    pub fn archive_project(
        &self,
        id: &ProjectId,
        expected_version: u32,
    ) -> Result<Project, AppError> {
        self.store.set_project_status(
            id,
            ProjectStatus::Archived,
            expected_version,
            self.clock.now(),
        )
    }
    pub fn restore_project(
        &self,
        id: &ProjectId,
        expected_version: u32,
    ) -> Result<Project, AppError> {
        self.store
            .set_project_status(id, ProjectStatus::Draft, expected_version, self.clock.now())
    }
    pub fn get_brief(&self, id: &ProjectId) -> Result<Option<DesignBrief>, AppError> {
        self.store.get_brief(id)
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
        self.get_project(project_id)?;
        let now = self.clock.now();
        let brief = match self.store.get_brief(project_id)? {
            None => {
                if expected_version.is_some() {
                    return Err(AppError::Conflict("brief does not exist yet".into()));
                }
                DesignBrief::new(
                    project_id.clone(),
                    facts,
                    assumptions,
                    unknowns,
                    actor_id,
                    now,
                )?
            }
            Some(current) => match expected_version {
                Some(expected) if expected == current.version => {
                    current.next_version(facts, assumptions, unknowns, actor_id, now)?
                }
                Some(expected) => {
                    return Err(AppError::Conflict(format!(
                        "brief version {expected} does not match current version {}",
                        current.version
                    )))
                }
                None => {
                    return Err(AppError::Conflict(
                        "updating a brief requires expected version (If-Match)".into(),
                    ))
                }
            },
        };
        self.store.save_brief(&brief, expected_version)
    }
    /// Resumable workspace snapshot: project plus its current brief.
    pub fn workspace(&self, id: &ProjectId) -> Result<(Project, Option<DesignBrief>), AppError> {
        Ok((self.get_project(id)?, self.store.get_brief(id)?))
    }
    /// No Penpot write may start before explicit human confirmation; this call has no side effects.
    pub fn authorize_penpot_write(
        &self,
        actor_type: SubjectType,
        actor_id: &str,
        human_confirmed: bool,
    ) -> Result<(), AppError> {
        if actor_type != SubjectType::HumanUser || actor_id.trim().is_empty() || !human_confirmed {
            return Err(AppError::Forbidden(
                "Penpot write requires explicit confirmation by a human user".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportFileInput {
    pub path: String,
    pub sha256: Sha256Digest,
    pub size_bytes: u64,
    pub rights: OriginKind,
    pub permissions: OperationFlags,
    pub evidence: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportDisposition {
    Pending,
    Quarantined,
    Duplicate,
}

impl ImportDisposition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Quarantined => "quarantined",
            Self::Duplicate => "duplicate",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestFile {
    pub path: String,
    pub sha256: Sha256Digest,
    pub size_bytes: u64,
    pub rights: OriginKind,
    pub permissions: OperationFlags,
    pub toggles: BTreeMap<&'static str, bool>,
    pub evidence: String,
    pub disposition: ImportDisposition,
}

impl ManifestFile {
    pub fn permission_toggles(flags: &OperationFlags) -> BTreeMap<&'static str, bool> {
        BTreeMap::from([
            ("display", flags.can_display),
            ("analyze_transiently", flags.can_analyze_transiently),
            ("store_metadata", flags.can_store_metadata),
            ("persist_binary", flags.can_persist_binary),
            ("cache", flags.can_cache),
            ("index_text", flags.can_index_text),
            ("store_derived_summary", flags.can_store_derived_summary),
            ("embed", flags.can_embed),
            ("export", flags.can_export),
        ])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl ImportStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
    pub fn parse(value: &str) -> Result<Self, AppError> {
        Ok(match value {
            "queued" => Self::Queued,
            "running" => Self::Running,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => {
                return Err(AppError::Validation(format!(
                    "unknown import status: {value}"
                )))
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportBatch {
    pub id: String,
    pub import_mode: String,
    pub files: Vec<ManifestFile>,
    pub status: ImportStatus,
    pub processed_files: usize,
    pub total_files: usize,
    pub error: Option<String>,
    pub attempt: u32,
    pub stage_dir: Option<String>,
    pub created_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl ImportBatch {
    pub fn queued_files(&self) -> usize {
        self.files
            .iter()
            .filter(|f| f.disposition == ImportDisposition::Pending)
            .count()
    }
    pub fn quarantined_files(&self) -> usize {
        self.files
            .iter()
            .filter(|f| f.disposition == ImportDisposition::Quarantined)
            .count()
    }
}

pub trait ImportPort: Send + Sync {
    fn put_import_batch(&self, batch: &ImportBatch) -> Result<(), AppError>;
    fn get_import_batch(&self, id: &str) -> Result<Option<ImportBatch>, AppError>;
    fn list_import_batches(&self) -> Result<Vec<ImportBatch>, AppError>;
    fn sha256_already_stored(&self, digest: &Sha256Digest) -> Result<bool, AppError>;
}

pub struct ImportService<P: ImportPort> {
    store: P,
    clock: Box<dyn Clock>,
}

impl<P: ImportPort> ImportService<P> {
    pub fn new(store: P, clock: Box<dyn Clock>) -> Self {
        Self { store, clock }
    }
    pub fn store(&self) -> &P {
        &self.store
    }

    /// Only the explicit user-selected list is considered; directories are never scanned.
    pub fn declare_import(
        &self,
        import_mode: &str,
        selected_files: Vec<ImportFileInput>,
        stage_dir: Option<PathBuf>,
    ) -> Result<ImportBatch, AppError> {
        if import_mode.trim().is_empty() {
            return Err(AppError::Validation("import mode is required".into()));
        }
        if selected_files.is_empty() {
            return Err(AppError::Validation(
                "at least one user-selected file is required".into(),
            ));
        }
        if let Some(dir) = &stage_dir {
            let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            if !dir.is_absolute() || !name.starts_with("diw-stage-") {
                return Err(AppError::Validation(
                    "staging directory must be an absolute diw-stage-* path".into(),
                ));
            }
        }
        let now = self.clock.now();
        let id = next_id("import", now);
        let mut seen = std::collections::HashSet::new();
        let mut files = Vec::with_capacity(selected_files.len());
        for input in selected_files {
            validate_relative_path(&input.path)?;
            if input.evidence.trim().is_empty() {
                return Err(AppError::Validation(format!(
                    "rights evidence is required for {}",
                    input.path
                )));
            }
            let duplicate = !seen.insert(input.sha256.as_str().to_string())
                || self.store.sha256_already_stored(&input.sha256)?;
            let disposition = if duplicate {
                ImportDisposition::Duplicate
            } else if matches!(
                input.rights,
                OriginKind::Unknown | OriginKind::TransientExternal
            ) {
                // Unknown or transient rights never enter the active library.
                ImportDisposition::Quarantined
            } else {
                ImportDisposition::Pending
            };
            files.push(ManifestFile {
                toggles: ManifestFile::permission_toggles(&input.permissions),
                path: input.path,
                sha256: input.sha256,
                size_bytes: input.size_bytes,
                rights: input.rights,
                permissions: input.permissions,
                evidence: input.evidence,
                disposition,
            });
        }
        let batch = ImportBatch {
            id,
            import_mode: import_mode.to_string(),
            total_files: files.len(),
            processed_files: 0,
            files,
            status: ImportStatus::Queued,
            error: None,
            attempt: 0,
            stage_dir: stage_dir.map(|p| p.to_string_lossy().into_owned()),
            created_at: now,
            finished_at: None,
        };
        self.store.put_import_batch(&batch)?;
        Ok(batch)
    }

    pub fn get(&self, id: &str) -> Result<ImportBatch, AppError> {
        self.store
            .get_import_batch(id)?
            .ok_or_else(|| AppError::NotFound(format!("import batch {id}")))
    }
    pub fn mark_running(&self, id: &str) -> Result<ImportBatch, AppError> {
        let mut batch = self.get(id)?;
        require_status(&batch, ImportStatus::Queued)?;
        batch.status = ImportStatus::Running;
        self.store.put_import_batch(&batch)?;
        Ok(batch)
    }
    pub fn complete(&self, id: &str) -> Result<ImportBatch, AppError> {
        let mut batch = self.get(id)?;
        require_status(&batch, ImportStatus::Running)?;
        batch.processed_files = batch.queued_files();
        batch.status = ImportStatus::Completed;
        batch.finished_at = Some(self.clock.now());
        self.store.put_import_batch(&batch)?;
        Ok(batch)
    }
    pub fn fail(&self, id: &str, message: &str) -> Result<ImportBatch, AppError> {
        let mut batch = self.get(id)?;
        if matches!(
            batch.status,
            ImportStatus::Completed | ImportStatus::Cancelled
        ) {
            return Err(AppError::Conflict("cannot fail a finished import".into()));
        }
        batch.status = ImportStatus::Failed;
        batch.error = Some(message.to_string());
        self.store.put_import_batch(&batch)?;
        Ok(batch)
    }
    pub fn retry_failed(&self, id: &str) -> Result<ImportBatch, AppError> {
        let mut batch = self.get(id)?;
        require_status(&batch, ImportStatus::Failed)?;
        batch.status = ImportStatus::Queued;
        batch.error = None;
        batch.finished_at = None;
        batch.attempt = batch.attempt.saturating_add(1);
        self.store.put_import_batch(&batch)?;
        Ok(batch)
    }
    pub fn cancel(&self, id: &str) -> Result<ImportBatch, AppError> {
        let mut batch = self.get(id)?;
        if matches!(
            batch.status,
            ImportStatus::Completed | ImportStatus::Cancelled
        ) {
            return Err(AppError::Conflict("import is already finished".into()));
        }
        batch.status = ImportStatus::Cancelled;
        batch.finished_at = Some(self.clock.now());
        self.store.put_import_batch(&batch)?;
        if let Some(dir) = &batch.stage_dir {
            let path = PathBuf::from(dir);
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if path.is_absolute() && name.starts_with("diw-stage-") && path.exists() {
                std::fs::remove_dir_all(&path)
                    .map_err(|e| AppError::Storage(format!("cleanup staging: {e}")))?;
            }
        }
        Ok(batch)
    }
    /// Called after process restart: interrupted running batches return to queued.
    pub fn recover_after_restart(&self) -> Result<Vec<ImportBatch>, AppError> {
        let mut batches = self.store.list_import_batches()?;
        for batch in &mut batches {
            if batch.status == ImportStatus::Running {
                batch.status = ImportStatus::Queued;
                self.store.put_import_batch(batch)?;
            }
        }
        Ok(batches
            .into_iter()
            .filter(|b| matches!(b.status, ImportStatus::Queued | ImportStatus::Failed))
            .collect())
    }
}

fn require_status(batch: &ImportBatch, expected: ImportStatus) -> Result<(), AppError> {
    if batch.status != expected {
        return Err(AppError::Conflict(format!(
            "import {} is {}, expected {}",
            batch.id,
            batch.status.as_str(),
            expected.as_str()
        )));
    }
    Ok(())
}

fn validate_relative_path(path: &str) -> Result<(), AppError> {
    if path.is_empty() || path.contains('\0') || path.contains('\\') {
        return Err(AppError::Validation(format!(
            "invalid selected file path: {path}"
        )));
    }
    let p = std::path::Path::new(path);
    if p.is_absolute() {
        return Err(AppError::Validation(format!(
            "absolute selected path is not allowed: {path}"
        )));
    }
    if p.components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(AppError::Validation(format!(
            "selected path escapes or is not normalized: {path}"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceRelationship {
    pub id: String,
    pub source_entity_id: String,
    pub target_entity_id: String,
    pub relation_type: String,
    pub created_by: String,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub deleted_by: Option<String>,
}

pub trait KnowledgePort: Send + Sync {
    fn save_reference(
        &self,
        record: &ReferenceRecord,
        actor_type: &str,
        actor_id: &str,
    ) -> Result<(), AppError>;
    fn get_reference(&self, entity_id: &str) -> Result<Option<ReferenceRecord>, AppError>;
    fn list_references(&self) -> Result<Vec<ReferenceRecord>, AppError>;
    fn load_reference_version(
        &self,
        entity_id: &str,
        version: u32,
    ) -> Result<Option<ReferenceRecord>, AppError>;
    fn put_relationship(&self, relationship: &ReferenceRelationship) -> Result<(), AppError>;
    fn get_relationship(&self, id: &str) -> Result<Option<ReferenceRelationship>, AppError>;
    fn mark_relationship_deleted(
        &self,
        id: &str,
        deleted_by: &str,
        now: DateTime<Utc>,
    ) -> Result<ReferenceRelationship, AppError>;
    fn append_audit(&self, event: &AuditEvent) -> Result<(), AppError>;
    fn link_evidence(
        &self,
        entity_id: &str,
        evidence_id: &str,
        actor_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError>;
}

pub struct KnowledgeService<K: KnowledgePort> {
    store: K,
    clock: Box<dyn Clock>,
}

impl<K: KnowledgePort> KnowledgeService<K> {
    pub fn new(store: K, clock: Box<dyn Clock>) -> Self {
        Self { store, clock }
    }
    pub fn store(&self) -> &K {
        &self.store
    }
    pub fn record_machine_observation(
        &self,
        entity_id: &str,
        kind: EntityKind,
        observation: serde_json::Value,
        confidence: f64,
    ) -> Result<ReferenceRecord, AppError> {
        let now = self.clock.now();
        let mut record = match self.store.get_reference(entity_id)? {
            Some(existing) => {
                if existing.deleted_at.is_some() {
                    return Err(AppError::Conflict("reference is deleted".into()));
                }
                existing
            }
            None => ReferenceRecord::from_machine(
                entity_id,
                kind,
                observation.clone(),
                confidence,
                now,
            )?,
        };
        if record.kind == kind {
            record.apply_machine_observation(observation, confidence, now)?;
        } else if record.created_at == now && record.version == 1 {
            record.apply_machine_observation(observation, confidence, now)?;
        } else if record.version == 1 && record.updated_by == "machine" {
            record.kind = kind;
            record.apply_machine_observation(observation, confidence, now)?;
        } else {
            return Err(AppError::Conflict(
                "machine update cannot change entity kind".into(),
            ));
        }
        self.store
            .save_reference(&record, "agent_host", "machine")?;
        Ok(record)
    }
    pub fn get(&self, entity_id: &str) -> Result<ReferenceRecord, AppError> {
        self.store
            .get_reference(entity_id)?
            .ok_or_else(|| AppError::NotFound(format!("reference {entity_id}")))
    }
    pub fn confirm_entity(
        &self,
        entity_id: &str,
        actor_type: SubjectType,
        actor_id: &str,
        title: &str,
        tags: Vec<String>,
        fields: BTreeMap<String, String>,
        expected_version: u32,
    ) -> Result<ReferenceRecord, AppError> {
        if actor_type != SubjectType::HumanUser || actor_id.trim().is_empty() {
            return Err(AppError::Forbidden(
                "only an explicit human user may confirm a reference".into(),
            ));
        }
        let mut record = self.get(entity_id)?;
        if record.deleted_at.is_some() {
            return Err(AppError::Conflict("reference is deleted".into()));
        }
        if record.version != expected_version {
            return Err(AppError::Conflict(format!(
                "reference version {expected_version} does not match {}",
                record.version
            )));
        }
        record.confirm(actor_type, actor_id, title, tags, fields, self.clock.now())?;
        self.store
            .save_reference(&record, actor_type.as_str(), actor_id)?;
        Ok(record)
    }
    pub fn reject_entity(
        &self,
        entity_id: &str,
        actor_type: SubjectType,
        actor_id: &str,
        expected_version: u32,
    ) -> Result<ReferenceRecord, AppError> {
        if actor_type != SubjectType::HumanUser || actor_id.trim().is_empty() {
            return Err(AppError::Forbidden(
                "only an explicit human user may reject a reference".into(),
            ));
        }
        let mut record = self.get(entity_id)?;
        if record.version != expected_version {
            return Err(AppError::Conflict("reference version conflict".into()));
        }
        record.reject_human(actor_type, actor_id, self.clock.now())?;
        self.store
            .save_reference(&record, actor_type.as_str(), actor_id)?;
        Ok(record)
    }
    pub fn restore_version(
        &self,
        entity_id: &str,
        version: u32,
        actor_type: SubjectType,
        actor_id: &str,
        expected_version: u32,
    ) -> Result<ReferenceRecord, AppError> {
        if actor_type != SubjectType::HumanUser || actor_id.trim().is_empty() {
            return Err(AppError::Forbidden(
                "only a human user may restore a version".into(),
            ));
        }
        let current = self.get(entity_id)?;
        if current.version != expected_version {
            return Err(AppError::Conflict("reference version conflict".into()));
        }
        let snapshot = self
            .store
            .load_reference_version(entity_id, version)?
            .ok_or_else(|| AppError::NotFound(format!("reference version {version}")))?;
        let now = self.clock.now();
        let mut restored = snapshot;
        restored.entity_id = current.entity_id;
        restored.version = current.version + 1;
        restored.updated_by = actor_id.to_string();
        restored.updated_at = now;
        restored.deleted_at = current.deleted_at;
        self.store
            .save_reference(&restored, actor_type.as_str(), actor_id)?;
        Ok(restored)
    }
    pub fn create_relationship(
        &self,
        actor_type: SubjectType,
        actor_id: &str,
        source_entity_id: &str,
        target_entity_id: &str,
        relation_type: &str,
    ) -> Result<ReferenceRelationship, AppError> {
        if actor_type != SubjectType::HumanUser || actor_id.trim().is_empty() {
            return Err(AppError::Forbidden(
                "only a human user may curate relationships".into(),
            ));
        }
        if relation_type.trim().is_empty() {
            return Err(AppError::Validation("relation type is required".into()));
        }
        let now = self.clock.now();
        let id = next_id("rel", now);
        let relationship = ReferenceRelationship {
            id,
            source_entity_id: source_entity_id.to_string(),
            target_entity_id: target_entity_id.to_string(),
            relation_type: relation_type.to_string(),
            created_by: actor_id.to_string(),
            version: 1,
            created_at: now,
            deleted_at: None,
            deleted_by: None,
        };
        self.store.put_relationship(&relationship)?;
        Ok(relationship)
    }
    /// Deletion is soft: the relationship row stays for foreign keys and an audit event is written.
    pub fn delete_relationship(
        &self,
        relationship_id: &str,
        actor_type: SubjectType,
        actor_id: &str,
    ) -> Result<ReferenceRelationship, AppError> {
        if actor_type != SubjectType::HumanUser || actor_id.trim().is_empty() {
            return Err(AppError::Forbidden(
                "only a human user may delete relationships".into(),
            ));
        }
        let now = self.clock.now();
        let deleted = self
            .store
            .mark_relationship_deleted(relationship_id, actor_id, now)?;
        self.store.append_audit(&AuditEvent {
            id: next_id("audit", now),
            actor_type,
            actor_id: actor_id.to_string(),
            action: "reference_relationship.delete".into(),
            resource_type: "reference_relationship".into(),
            resource_id: relationship_id.to_string(),
            outcome: "allowed".into(),
            reason_code: None,
            request_id: None,
            payload_redacted: serde_json::json!({
                "source_entity_id": deleted.source_entity_id,
                "target_entity_id": deleted.target_entity_id,
                "relation_type": deleted.relation_type
            }),
            created_at: now,
        })?;
        Ok(deleted)
    }
    pub fn link_evidence(
        &self,
        entity_id: &str,
        evidence_id: &str,
        actor_type: SubjectType,
        actor_id: &str,
    ) -> Result<(), AppError> {
        if actor_type != SubjectType::HumanUser || actor_id.trim().is_empty() {
            return Err(AppError::Forbidden(
                "only a human user may link evidence".into(),
            ));
        }
        self.get(entity_id)?;
        self.store
            .link_evidence(entity_id, evidence_id, actor_id, self.clock.now())
    }
}

/// Re-exported for adapters that build confirmation payloads.
pub fn confirmed_fields_from(record: &ReferenceRecord) -> Option<&ConfirmedFields> {
    record.confirmed.as_ref()
}

impl<T: ProjectPort + ?Sized> ProjectPort for &T {
    fn insert_project(&self, project: &Project) -> Result<(), AppError> {
        (**self).insert_project(project)
    }
    fn get_project(&self, id: &ProjectId) -> Result<Option<Project>, AppError> {
        (**self).get_project(id)
    }
    fn list_projects(&self) -> Result<Vec<Project>, AppError> {
        (**self).list_projects()
    }
    fn rename_project(
        &self,
        id: &ProjectId,
        new_name: &str,
        expected_version: u32,
        now: DateTime<Utc>,
    ) -> Result<Project, AppError> {
        (**self).rename_project(id, new_name, expected_version, now)
    }
    fn set_project_status(
        &self,
        id: &ProjectId,
        status: ProjectStatus,
        expected_version: u32,
        now: DateTime<Utc>,
    ) -> Result<Project, AppError> {
        (**self).set_project_status(id, status, expected_version, now)
    }
    fn get_brief(&self, project_id: &ProjectId) -> Result<Option<DesignBrief>, AppError> {
        (**self).get_brief(project_id)
    }
    fn save_brief(
        &self,
        brief: &DesignBrief,
        expected_version: Option<u32>,
    ) -> Result<DesignBrief, AppError> {
        (**self).save_brief(brief, expected_version)
    }
}

impl<T: ImportPort + ?Sized> ImportPort for &T {
    fn put_import_batch(&self, batch: &ImportBatch) -> Result<(), AppError> {
        (**self).put_import_batch(batch)
    }
    fn get_import_batch(&self, id: &str) -> Result<Option<ImportBatch>, AppError> {
        (**self).get_import_batch(id)
    }
    fn list_import_batches(&self) -> Result<Vec<ImportBatch>, AppError> {
        (**self).list_import_batches()
    }
    fn sha256_already_stored(&self, digest: &Sha256Digest) -> Result<bool, AppError> {
        (**self).sha256_already_stored(digest)
    }
}

impl<T: KnowledgePort + ?Sized> KnowledgePort for &T {
    fn save_reference(
        &self,
        record: &ReferenceRecord,
        actor_type: &str,
        actor_id: &str,
    ) -> Result<(), AppError> {
        (**self).save_reference(record, actor_type, actor_id)
    }
    fn get_reference(&self, entity_id: &str) -> Result<Option<ReferenceRecord>, AppError> {
        (**self).get_reference(entity_id)
    }
    fn list_references(&self) -> Result<Vec<ReferenceRecord>, AppError> {
        (**self).list_references()
    }
    fn load_reference_version(
        &self,
        entity_id: &str,
        version: u32,
    ) -> Result<Option<ReferenceRecord>, AppError> {
        (**self).load_reference_version(entity_id, version)
    }
    fn put_relationship(&self, relationship: &ReferenceRelationship) -> Result<(), AppError> {
        (**self).put_relationship(relationship)
    }
    fn get_relationship(&self, id: &str) -> Result<Option<ReferenceRelationship>, AppError> {
        (**self).get_relationship(id)
    }
    fn mark_relationship_deleted(
        &self,
        id: &str,
        deleted_by: &str,
        now: DateTime<Utc>,
    ) -> Result<ReferenceRelationship, AppError> {
        (**self).mark_relationship_deleted(id, deleted_by, now)
    }
    fn append_audit(&self, event: &AuditEvent) -> Result<(), AppError> {
        (**self).append_audit(event)
    }
    fn link_evidence(
        &self,
        entity_id: &str,
        evidence_id: &str,
        actor_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        (**self).link_evidence(entity_id, evidence_id, actor_id, now)
    }
}
