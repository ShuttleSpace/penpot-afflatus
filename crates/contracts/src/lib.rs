//! Transport DTOs for REST/MCP. Deliberately separate from domain aggregates and SQL rows.
use chrono::{DateTime, Utc};
use schemars::{schema_for, JsonSchema};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

pub const CONTRACT_VERSION: &str = "1.0.0";
pub const SCHEMA_BASE: &str = "https://schemas.design-intelligence.local/v1/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError(pub String);

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ValidationError {}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .next()
            .map(|b| b.is_ascii_alphanumeric())
            .unwrap_or(false)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

fn valid_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Closed, validated identifier DTO newtype.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct IdDto(String);

impl<'de> Deserialize<'de> for IdDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

impl IdDto {
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        if valid_id(&value) {
            Ok(Self(value))
        } else {
            Err(ValidationError(format!("invalid id: {value}")))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl JsonSchema for IdDto {
    fn schema_name() -> String {
        "Id".to_string()
    }
    fn json_schema(gen: &mut schemars::gen::SchemaGenerator) -> schemars::schema::Schema {
        let mut schema = gen.subschema_for::<String>().into_object();
        schema.string().min_length = Some(1);
        schema.string().max_length = Some(128);
        schema.string().pattern = Some("^[A-Za-z0-9][A-Za-z0-9._:-]*$".into());
        schemars::schema::SchemaObject {
            metadata: Some(Box::new(schemars::schema::Metadata {
                title: Some("Id".into()),
                description: Some("Opaque validated identifier".into()),
                ..Default::default()
            })),
            ..schema.into()
        }
        .into()
    }
}

/// SHA-256 digest serialized as 64 lowercase hex characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct Sha256Dto(String);

impl<'de> Deserialize<'de> for Sha256Dto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

impl Sha256Dto {
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        if valid_sha256(&value) {
            Ok(Self(value))
        } else {
            Err(ValidationError("invalid sha256 digest".into()))
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl JsonSchema for Sha256Dto {
    fn schema_name() -> String {
        "Sha256".to_string()
    }
    fn json_schema(gen: &mut schemars::gen::SchemaGenerator) -> schemars::schema::Schema {
        let mut schema = gen.subschema_for::<String>().into_object();
        schema.string().min_length = Some(64);
        schema.string().max_length = Some(64);
        schema.string().pattern = Some("^[0-9a-f]{64}$".into());
        schema.into()
    }
}

/// Bounded confidence (0.0..=1.0). NaN and infinity are rejected.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ConfidenceDto(f32);

impl<'de> Deserialize<'de> for ConfidenceDto {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = f32::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

impl ConfidenceDto {
    pub fn new(value: f32) -> Result<Self, ValidationError> {
        if value.is_finite() && (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(ValidationError(
                "confidence must be finite and in 0.0..=1.0".into(),
            ))
        }
    }
    pub fn value(self) -> f32 {
        self.0
    }
}

impl JsonSchema for ConfidenceDto {
    fn schema_name() -> String {
        "Confidence".to_string()
    }
    fn json_schema(gen: &mut schemars::gen::SchemaGenerator) -> schemars::schema::Schema {
        let mut schema = gen.subschema_for::<f32>().into_object();
        schema.number().minimum = Some(0.0);
        schema.number().maximum = Some(1.0);
        schema.into()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ApiMetaDto {
    pub request_id: IdDto,
    pub api_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_time: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ErrorDto {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    #[serde(default)]
    pub details: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub correlation_id: Option<IdDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ApiErrorEnvelope {
    pub error: ErrorDto,
    pub meta: ApiMetaDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SuccessEnvelope<T> {
    pub data: T,
    pub meta: ApiMetaDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct PageDto<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
    pub limit: u16,
}

impl<T> PageDto<T> {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.limit == 0 || self.limit > 200 {
            return Err(ValidationError("limit must be 1..=200".into()));
        }
        if self.items.len() > 1000 {
            return Err(ValidationError("items exceeds 1000".into()));
        }
        if self
            .next_cursor
            .as_ref()
            .map(|c| c.len() > 4096)
            .unwrap_or(false)
        {
            return Err(ValidationError("next_cursor too long".into()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatusDto {
    Draft,
    Active,
    Archived,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlatformDto {
    Ios,
    Android,
    Web,
    Desktop,
    Harmonyos,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ProjectDto {
    pub id: IdDto,
    pub name: String,
    pub status: ProjectStatusDto,
    pub platforms: Vec<PlatformDto>,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<DateTime<Utc>>,
}

impl ProjectDto {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.name.is_empty() || self.name.chars().count() > 120 {
            return Err(ValidationError(
                "project name must be 1..=120 characters".into(),
            ));
        }
        if self.version == 0 {
            return Err(ValidationError("version must be >= 1".into()));
        }
        if self.platforms.len() > 12 {
            return Err(ValidationError("platforms exceeds 12".into()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CreateProjectRequest {
    pub name: String,
    pub platforms: Vec<PlatformDto>,
}

impl CreateProjectRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.name.is_empty() || self.name.chars().count() > 120 {
            return Err(ValidationError(
                "project name must be 1..=120 characters".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceOriginDto {
    UserOwned,
    OpenLicensed,
    AuthorizedExternal,
    TransientExternal,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PolicyStatusDto {
    PendingReview,
    Active,
    Revoked,
    Expired,
    Unknown,
}

/// Explicit per-operation permission vector. Every flag is required: missing flags are invalid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SourcePolicyDto {
    pub id: IdDto,
    pub source_id: IdDto,
    pub version: String,
    pub origin: SourceOriginDto,
    pub policy_status: PolicyStatusDto,
    pub can_display: bool,
    pub can_analyze_transiently: bool,
    pub can_store_metadata: bool,
    pub can_persist_binary: bool,
    pub can_cache: bool,
    pub can_index_text: bool,
    pub can_store_derived_summary: bool,
    pub can_embed: bool,
    pub can_export: bool,
    pub requires_attribution: bool,
    pub retention_ttl_seconds: u64,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct AssetDto {
    pub id: IdDto,
    pub sha256: Sha256Dto,
    pub mime_type: String,
    pub size_bytes: u64,
    pub origin_kind: SourceOriginDto,
    pub rights_state: PolicyStatusDto,
    pub policy_snapshot_id: Option<IdDto>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct DesignBriefDto {
    pub project_id: IdDto,
    pub version: u32,
    pub content: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub struct PenpotOperationDto {
    pub operation_id: IdDto,
    #[serde(flatten)]
    pub operation: PenpotOperationKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PenpotOperationKind {
    CreatePage {
        target_ref: String,
        payload: CreatePagePayload,
        risk: RiskDto,
    },
    CreateFrame {
        target_ref: String,
        payload: CreateFramePayload,
        risk: RiskDto,
    },
    CreateShape {
        target_ref: String,
        payload: CreateShapePayload,
        risk: RiskDto,
    },
    SetDesignToken {
        target_ref: String,
        payload: SetDesignTokenPayload,
        risk: RiskDto,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RiskDto {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CreatePagePayload {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CreateFramePayload {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub layout_mode: LayoutModeDto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutModeDto {
    Absolute,
    Stack,
    Grid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct CreateShapePayload {
    pub name: String,
    pub shape_type: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct SetDesignTokenPayload {
    pub token_name: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum JobStatusDto {
    Queued,
    Running,
    Succeeded,
    Failed,
    Blocked,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct JobDto {
    pub id: IdDto,
    #[serde(rename = "type")]
    pub job_type: String,
    pub status: JobStatusDto,
    pub attempts: u32,
    pub available_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowTaskStateDto {
    Pending,
    Ready,
    Running,
    WaitingApproval,
    Succeeded,
    Failed,
    Blocked,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct WorkflowTaskDto {
    pub id: IdDto,
    pub workflow_run_id: IdDto,
    pub task_key: String,
    pub task_type: String,
    pub state: WorkflowTaskStateDto,
    pub idempotency_key: IdDto,
    pub attempts: u32,
    pub max_attempts: u32,
    pub available_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct AuditEventDto {
    pub id: IdDto,
    pub actor_type: String,
    pub actor_id: String,
    pub action: String,
    pub resource_type: String,
    pub resource_id: String,
    pub outcome: String,
    pub reason_code: Option<String>,
    pub request_id: Option<String>,
    pub payload_redacted: Map<String, Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct VerificationEventDto {
    pub id: IdDto,
    pub evidence_id: IdDto,
    pub verifier: String,
    pub decision: String,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct ChangeSetDto {
    pub id: IdDto,
    pub base_snapshot_hash: Sha256Dto,
    pub content_hash: Sha256Dto,
    pub operations: Vec<PenpotOperationDto>,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct WorkflowRunDto {
    pub id: IdDto,
    pub project_id: IdDto,
    pub workflow_type: String,
    pub status: String,
    pub current_stage: String,
    pub context_version: u32,
}

impl PenpotOperationDto {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.operation_id.as_str().is_empty() {
            return Err(ValidationError("operation_id required".into()));
        }
        if let PenpotOperationKind::CreateFrame { payload, .. } = &self.operation {
            if !(payload.width.is_finite() && payload.height.is_finite()) {
                return Err(ValidationError("frame dimensions must be finite".into()));
            }
            if payload.width <= 0.0 || payload.height <= 0.0 {
                return Err(ValidationError("frame dimensions must be positive".into()));
            }
        }
        Ok(())
    }
}

fn finalize_schema(name: &str, title: &str, mut schema: Value) -> Value {
    let id = format!("{SCHEMA_BASE}{name}.schema.json");
    if let Value::Object(map) = &mut schema {
        map.insert(
            "$schema".into(),
            json!("https://json-schema.org/draft/2020-12/schema"),
        );
        map.insert("$id".into(), json!(id));
        map.insert("title".into(), json!(title));
        map.insert("x-contract-version".into(), json!(CONTRACT_VERSION));
    }
    schema
}

fn schema_value<T: JsonSchema>() -> Value {
    serde_json::to_value(schema_for!(T)).expect("schema serialization cannot fail")
}

/// All generated client/transport schema snapshots keyed by stable schema file stem.
pub fn all_schemas() -> BTreeMap<&'static str, Value> {
    let mut schemas = BTreeMap::new();
    schemas.insert(
        "meta",
        finalize_schema("meta", "ApiMetaDto", schema_value::<ApiMetaDto>()),
    );
    schemas.insert(
        "error",
        finalize_schema(
            "error",
            "ApiErrorEnvelope",
            schema_value::<ApiErrorEnvelope>(),
        ),
    );
    schemas.insert(
        "project",
        finalize_schema("project", "ProjectDto", schema_value::<ProjectDto>()),
    );
    schemas.insert(
        "source-policy",
        finalize_schema(
            "source-policy",
            "SourcePolicyDto",
            schema_value::<SourcePolicyDto>(),
        ),
    );
    schemas.insert(
        "asset",
        finalize_schema("asset", "AssetDto", schema_value::<AssetDto>()),
    );
    schemas.insert(
        "design-brief",
        finalize_schema(
            "design-brief",
            "DesignBriefDto",
            schema_value::<DesignBriefDto>(),
        ),
    );
    schemas.insert(
        "penpot-operation",
        finalize_schema(
            "penpot-operation",
            "PenpotOperationDto",
            schema_value::<PenpotOperationDto>(),
        ),
    );
    schemas.insert(
        "job",
        finalize_schema("job", "JobDto", schema_value::<JobDto>()),
    );
    schemas.insert(
        "workflow-task",
        finalize_schema(
            "workflow-task",
            "WorkflowTaskDto",
            schema_value::<WorkflowTaskDto>(),
        ),
    );
    schemas.insert(
        "workflow-run",
        finalize_schema(
            "workflow-run",
            "WorkflowRunDto",
            schema_value::<WorkflowRunDto>(),
        ),
    );
    schemas.insert(
        "audit-event",
        finalize_schema(
            "audit-event",
            "AuditEventDto",
            schema_value::<AuditEventDto>(),
        ),
    );
    schemas.insert(
        "verification-event",
        finalize_schema(
            "verification-event",
            "VerificationEventDto",
            schema_value::<VerificationEventDto>(),
        ),
    );
    schemas.insert(
        "changeset",
        finalize_schema("changeset", "ChangeSetDto", schema_value::<ChangeSetDto>()),
    );
    schemas
}

/// Write all schema snapshots to a directory. Callers should generate into a temporary directory
/// and compare against committed snapshots; generation is deterministic.
pub fn generate_snapshots(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    for (name, schema) in all_schemas() {
        let mut text = serde_json::to_string_pretty(&schema)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
        text.push('\n');
        fs::write(dir.join(format!("{name}.schema.json")), text)?;
    }
    Ok(())
}

pub fn page_schema() -> Value {
    finalize_schema("page", "PageDto", schema_value::<PageDto<Value>>())
}

pub fn success_envelope_schema() -> Value {
    finalize_schema(
        "success-envelope",
        "SuccessEnvelope",
        schema_value::<SuccessEnvelope<Value>>(),
    )
}
