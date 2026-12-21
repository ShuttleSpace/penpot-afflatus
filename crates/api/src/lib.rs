//! REST/SSE transport contracts and thin use-case adapters.
//! Routes translate HTTP DTOs and map errors; all policy and state changes stay in services.
use di_application::phase2::{
    ImportFileInput, ImportPort, ImportService, KnowledgePort, KnowledgeService, ProjectPort,
    ProjectService,
};
use di_application::AppError;
use di_contracts::{CreateProjectRequest, DesignBriefDto, IdDto, ProjectDto, ProjectStatusDto};
use di_domain::{OperationFlags, OriginKind, ProjectId, Sha256Digest, SubjectType};
use di_retrieval::{LibraryDetail, LibraryPage, LibraryQuery};
use di_storage::SqliteStore;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const API_VERSION: &str = "1.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApiError {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
    pub retryable: bool,
}

impl From<di_domain::DomainError> for ApiError {
    fn from(value: di_domain::DomainError) -> Self {
        AppError::from(value).into()
    }
}

impl From<AppError> for ApiError {
    fn from(value: AppError) -> Self {
        let (status, retryable) = match &value {
            AppError::Validation(_) => (422, false),
            AppError::NotFound(_) => (404, false),
            AppError::Forbidden(_) => (403, false),
            AppError::PolicyBlocked(_) => (409, false),
            AppError::Conflict(_) => (409, false),
            AppError::Storage(_) => (500, true),
            AppError::Provider(_) => (502, true),
        };
        Self {
            status,
            code: value.code(),
            message: value.to_string(),
            retryable,
        }
    }
}

/// Parses an HTTP If-Match precondition into a numeric aggregate version.
pub fn parse_if_match(header: Option<&str>) -> Result<u32, ApiError> {
    let raw = header.ok_or_else(|| ApiError {
        status: 428,
        code: "PRECONDITION_REQUIRED",
        message: "If-Match header is required for updates".into(),
        retryable: false,
    })?;
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix("W/")
        .unwrap_or(trimmed)
        .trim()
        .trim_matches('"');
    unquoted
        .parse::<u32>()
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(|| ApiError {
            status: 400,
            code: "INVALID_IF_MATCH",
            message: "If-Match must carry a positive integer version".into(),
            retryable: false,
        })
}

fn project_dto(project: di_domain::Project) -> ProjectDto {
    ProjectDto {
        id: IdDto::new(project.id.as_str()).expect("persisted project id is valid"),
        name: project.name,
        status: match project.status {
            di_domain::ProjectStatus::Draft => ProjectStatusDto::Draft,
            di_domain::ProjectStatus::Active => ProjectStatusDto::Active,
            di_domain::ProjectStatus::Archived => ProjectStatusDto::Archived,
        },
        platforms: Vec::new(),
        version: project.version,
        created_at: project.created_at,
        updated_at: project.updated_at,
        archived_at: project.archived_at,
    }
}

pub struct ProjectApi<S: ProjectPort> {
    service: ProjectService<S>,
}

impl<S: ProjectPort> ProjectApi<S> {
    pub fn new(service: ProjectService<S>) -> Self {
        Self { service }
    }

    pub fn create(&self, request: CreateProjectRequest) -> Result<ProjectDto, ApiError> {
        request.validate().map_err(|e| ApiError {
            status: 422,
            code: "VALIDATION_ERROR",
            message: e.to_string(),
            retryable: false,
        })?;
        Ok(project_dto(self.service.create_project(&request.name)?))
    }

    pub fn get(&self, id: &str) -> Result<ProjectDto, ApiError> {
        let id = ProjectId::parse(id).map_err(ApiError::from)?;
        Ok(project_dto(self.service.get_project(&id)?))
    }

    pub fn list(&self) -> Result<Vec<ProjectDto>, ApiError> {
        Ok(self
            .service
            .list_projects()?
            .into_iter()
            .map(project_dto)
            .collect())
    }

    pub fn rename(
        &self,
        id: &str,
        name: &str,
        if_match: Option<&str>,
    ) -> Result<ProjectDto, ApiError> {
        let version = parse_if_match(if_match)?;
        let id = ProjectId::parse(id).map_err(ApiError::from)?;
        Ok(project_dto(
            self.service.rename_project(&id, name, version)?,
        ))
    }

    pub fn archive(&self, id: &str, if_match: Option<&str>) -> Result<ProjectDto, ApiError> {
        let version = parse_if_match(if_match)?;
        let id = ProjectId::parse(id).map_err(ApiError::from)?;
        Ok(project_dto(self.service.archive_project(&id, version)?))
    }

    pub fn restore(&self, id: &str, if_match: Option<&str>) -> Result<ProjectDto, ApiError> {
        let version = parse_if_match(if_match)?;
        let id = ProjectId::parse(id).map_err(ApiError::from)?;
        Ok(project_dto(self.service.restore_project(&id, version)?))
    }

    pub fn save_brief(
        &self,
        project_id: &str,
        actor_id: &str,
        facts: Vec<String>,
        assumptions: Vec<String>,
        unknowns: Vec<String>,
        if_match: Option<&str>,
    ) -> Result<DesignBriefDto, ApiError> {
        let project_id = ProjectId::parse(project_id).map_err(ApiError::from)?;
        let expected = match if_match {
            Some(raw) => Some(parse_if_match(Some(raw))?),
            None => None,
        };
        let brief = self.service.save_brief(
            &project_id,
            actor_id,
            facts,
            assumptions,
            unknowns,
            expected,
        )?;
        Ok(DesignBriefDto {
            project_id: IdDto::new(project_id.as_str()).expect("valid project id"),
            version: brief.version,
            content: serde_json::json!({
                "facts": brief.facts,
                "assumptions": brief.assumptions,
                "unknowns": brief.unknowns,
                "updated_by": brief.updated_by,
                "updated_at": brief.updated_at,
            }),
        })
    }

    pub fn confirm_penpot_write(
        &self,
        actor_id: &str,
        human_confirmed: bool,
    ) -> Result<(), ApiError> {
        self.service
            .authorize_penpot_write(SubjectType::HumanUser, actor_id, human_confirmed)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ImportFileDto {
    pub path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub rights: String,
    #[serde(default)]
    pub permissions: serde_json::Value,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CreateImportRequest {
    pub import_mode: String,
    pub stage_dir: Option<String>,
    pub files: Vec<ImportFileDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportBatchDto {
    pub id: String,
    pub status: String,
    pub total_files: usize,
    pub processed_files: usize,
    pub files: Vec<ImportFileDto>,
    pub error: Option<String>,
    pub attempt: u32,
}

fn origin_from_str(raw: &str) -> Result<OriginKind, ApiError> {
    Ok(match raw {
        "user_owned" => OriginKind::UserOwned,
        "open_licensed" => OriginKind::OpenLicensed,
        "authorized_external" => OriginKind::AuthorizedExternal,
        "transient_external" => OriginKind::TransientExternal,
        "unknown" => OriginKind::Unknown,
        _ => {
            return Err(ApiError {
                status: 422,
                code: "VALIDATION_ERROR",
                message: format!("unknown rights declaration: {raw}"),
                retryable: false,
            })
        }
    })
}

fn flags_from_json(value: &serde_json::Value) -> Result<OperationFlags, ApiError> {
    if !value.is_object() && !value.is_null() {
        return Err(ApiError {
            status: 422,
            code: "VALIDATION_ERROR",
            message: "permissions must be an object".into(),
            retryable: false,
        });
    }
    let mut flags = OperationFlags::default();
    if let Some(obj) = value.as_object() {
        let get = |key: &str| obj.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
        flags.can_display = get("display");
        flags.can_analyze_transiently = get("analyze_transiently");
        flags.can_store_metadata = get("store_metadata");
        flags.can_persist_binary = get("persist_binary");
        flags.can_cache = get("cache");
        flags.can_index_text = get("index_text");
        flags.can_store_derived_summary = get("store_derived_summary");
        flags.can_embed = get("embed");
        flags.can_export = get("export");
    }
    Ok(flags)
}

pub struct ImportApi<P: ImportPort> {
    service: ImportService<P>,
}

impl<P: ImportPort> ImportApi<P> {
    pub fn new(service: ImportService<P>) -> Self {
        Self { service }
    }

    pub fn create(&self, request: CreateImportRequest) -> Result<ImportBatchDto, ApiError> {
        let mut files = Vec::with_capacity(request.files.len());
        for file in &request.files {
            files.push(ImportFileInput {
                sha256: Sha256Digest::parse(&file.sha256).map_err(ApiError::from)?,
                path: file.path.clone(),
                size_bytes: file.size_bytes,
                rights: origin_from_str(&file.rights)?,
                permissions: flags_from_json(&file.permissions)?,
                evidence: file.evidence.clone(),
            });
        }
        let batch = self.service.declare_import(
            &request.import_mode,
            files,
            request.stage_dir.map(std::path::PathBuf::from),
        )?;
        Ok(ImportBatchDto {
            id: batch.id,
            status: batch.status.as_str().into(),
            total_files: batch.total_files,
            processed_files: batch.processed_files,
            files: batch
                .files
                .iter()
                .map(|file| ImportFileDto {
                    path: file.path.clone(),
                    sha256: file.sha256.to_string(),
                    size_bytes: file.size_bytes,
                    rights: format!("{:?}", file.rights).to_lowercase(),
                    permissions: serde_json::to_value(
                        file.toggles.clone().into_iter().collect::<BTreeMap<_, _>>(),
                    )
                    .unwrap_or_default(),
                    evidence: file.evidence.clone(),
                })
                .collect(),
            error: batch.error,
            attempt: batch.attempt,
        })
    }

    pub fn get(&self, id: &str) -> Result<ImportBatchDto, ApiError> {
        let batch = self.service.get(id)?;
        Ok(ImportBatchDto {
            id: batch.id,
            status: batch.status.as_str().into(),
            total_files: batch.total_files,
            processed_files: batch.processed_files,
            files: batch
                .files
                .iter()
                .map(|file| ImportFileDto {
                    path: file.path.clone(),
                    sha256: file.sha256.to_string(),
                    size_bytes: file.size_bytes,
                    rights: format!("{:?}", file.rights).to_lowercase(),
                    permissions: serde_json::to_value(
                        file.toggles.clone().into_iter().collect::<BTreeMap<_, _>>(),
                    )
                    .unwrap_or_default(),
                    evidence: file.evidence.clone(),
                })
                .collect(),
            error: batch.error,
            attempt: batch.attempt,
        })
    }

    pub fn retry(&self, id: &str) -> Result<ImportBatchDto, ApiError> {
        let batch = self.service.retry_failed(id)?;
        self.get(&batch.id)
    }

    pub fn cancel(&self, id: &str) -> Result<ImportBatchDto, ApiError> {
        let batch = self.service.cancel(id)?;
        self.get(&batch.id)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct LibrarySearchRequest {
    #[serde(default)]
    pub entity_types: Vec<String>,
    #[serde(default)]
    pub rights_states: Vec<String>,
    #[serde(default)]
    pub min_confidence_millionths: Option<u32>,
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    20
}

pub struct LibraryApi;

impl LibraryApi {
    pub fn search(
        store: &SqliteStore,
        request: LibrarySearchRequest,
    ) -> Result<LibraryPage, ApiError> {
        let sort = match request.sort.as_str() {
            "" | "updated_desc" => di_retrieval::LibrarySort::UpdatedDesc,
            "title_asc" => di_retrieval::LibrarySort::TitleAsc,
            "confidence_desc" => di_retrieval::LibrarySort::ConfidenceDesc,
            other => {
                return Err(ApiError {
                    status: 422,
                    code: "VALIDATION_ERROR",
                    message: format!("unknown sort: {other}"),
                    retryable: false,
                })
            }
        };
        let query = LibraryQuery {
            entity_types: request.entity_types,
            rights_states: request.rights_states,
            min_confidence_millionths: request.min_confidence_millionths,
            tag: request.tag,
            text: request.text,
            sort,
        };
        Ok(di_retrieval::search(
            store,
            &query,
            request.cursor.as_deref(),
            request.limit,
        )?)
    }

    pub fn detail(
        store: &SqliteStore,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<LibraryDetail, ApiError> {
        Ok(di_retrieval::detail(store, entity_type, entity_id)?)
    }
}

pub struct KnowledgeApi<K: KnowledgePort> {
    service: KnowledgeService<K>,
}

impl<K: KnowledgePort> KnowledgeApi<K> {
    pub fn new(service: KnowledgeService<K>) -> Self {
        Self { service }
    }

    pub fn confirm(
        &self,
        entity_id: &str,
        title: String,
        tags: Vec<String>,
        fields: BTreeMap<String, String>,
        actor_id: &str,
        expected_version: u32,
    ) -> Result<di_domain::ReferenceRecord, ApiError> {
        Ok(self.service.confirm_entity(
            entity_id,
            SubjectType::HumanUser,
            actor_id,
            &title,
            tags,
            fields,
            expected_version,
        )?)
    }

    pub fn reject(
        &self,
        entity_id: &str,
        actor_id: &str,
        expected_version: u32,
    ) -> Result<di_domain::ReferenceRecord, ApiError> {
        Ok(self.service.reject_entity(
            entity_id,
            SubjectType::HumanUser,
            actor_id,
            expected_version,
        )?)
    }

    pub fn delete_relationship(
        &self,
        relationship_id: &str,
        actor_id: &str,
    ) -> Result<(), ApiError> {
        self.service
            .delete_relationship(relationship_id, SubjectType::HumanUser, actor_id)?;
        Ok(())
    }

    pub fn link_evidence(
        &self,
        entity_id: &str,
        evidence_id: &str,
        actor_id: &str,
    ) -> Result<(), ApiError> {
        self.service
            .link_evidence(entity_id, evidence_id, SubjectType::HumanUser, actor_id)?;
        Ok(())
    }
}
