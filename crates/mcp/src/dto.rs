//! MCP tool argument DTOs. Schemas are derived from the same types used by dispatch,
//! so a tool's published schema cannot drift from the validated input.
use di_contracts::IdDto;
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EmptyArgs {}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectArgs {
    pub project_id: IdDto,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProjectArgs {
    pub name: String,
    #[serde(default)]
    pub platforms: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateBriefArgs {
    pub project_id: IdDto,
    pub content: serde_json::Value,
    pub expected_version: u32,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchArgs {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub entity_types: Vec<String>,
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    20
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntityArgs {
    pub entity_type: String,
    pub entity_id: IdDto,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetArgs {
    pub asset_id: IdDto,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EvidenceArgs {
    pub project_id: IdDto,
    #[serde(default)]
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportArgs {
    pub project_id: IdDto,
    pub manifest: serde_json::Value,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisArgs {
    pub project_id: IdDto,
    pub entity_id: IdDto,
    pub capability: String,
    pub idempotency_key: String,
    pub input_ref: String,
    pub source_ref: String,
    pub policy_snapshot_id: IdDto,
    #[serde(default)]
    pub payload: serde_json::Value,
    #[serde(default)]
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyArgs {
    pub observation_id: IdDto,
    pub verifier: String,
    pub decision: String,
    pub rationale: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionArgs {
    pub project_id: IdDto,
    pub title: String,
    pub decision: String,
    pub rationale: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LockArgs {
    pub project_id: IdDto,
    pub entity_id: IdDto,
    pub purpose: String,
    pub policy_snapshot_id: IdDto,
    pub evidence_ids: Vec<IdDto>,
    pub locked_by: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewIssueArgs {
    pub project_id: IdDto,
    pub title: String,
    pub original_feedback: String,
    pub acceptance_criteria: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckpointArgs {
    pub project_id: IdDto,
    pub run_id: IdDto,
    pub checkpoint: serde_json::Value,
    pub expected_version: u32,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HandoffArgs {
    pub project_id: IdDto,
    pub version: u32,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportHandoffArgs {
    pub project_id: IdDto,
    pub baseline_id: IdDto,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionArgs {
    pub session_ref: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InspectFileArgs {
    pub session_ref: String,
    #[serde(default)]
    pub file_ref: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InspectPageArgs {
    pub session_ref: String,
    pub page_ref: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesignSystemArgs {
    pub session_ref: String,
    #[serde(default)]
    pub page_ref: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportPreviewArgs {
    pub session_ref: String,
    pub target_ref: String,
    pub format: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateChangeSetArgs {
    pub input: serde_json::Value,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeSetArgs {
    pub changeset_id: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApproveChangeSetArgs {
    pub changeset_id: String,
    pub approval_context: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewContextArgs {
    pub project_id: IdDto,
    pub review_issue_id: IdDto,
}
