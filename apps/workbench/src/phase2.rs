//! Phase 2 workspace composition: project, import, library and curation adapters.
use di_application::phase2::{
    ImportBatch, ImportDisposition, ImportFileInput, ImportService, ImportStatus, KnowledgeService,
    ProjectService,
};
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

    pub fn create_project(&self, name: &str) -> Result<Project, AppError> {
        self.projects().create_project(name)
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
