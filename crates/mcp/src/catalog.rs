//! Static `di_*` tool catalog. Every entry is backed by an Application use case,
//! and every input schema is generated from the DTO the dispatcher deserializes into.
use crate::dto;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    ControlledWrite,
}

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub access: Access,
    pub use_case: &'static str,
    pub capability: &'static str,
    pub input_schema: Map<String, Value>,
}

fn schema<T: JsonSchema>() -> Map<String, Value> {
    let value = serde_json::to_value(schemars::schema_for!(T)).expect("schema must serialize");
    match value {
        Value::Object(map) => map,
        _ => unreachable!("schemars always produces an object"),
    }
}

macro_rules! tool {
    ($name:expr, $desc:expr, $access:expr, $use_case:expr, $cap:expr, $dto:ty) => {
        ToolSpec {
            name: $name,
            description: $desc,
            access: $access,
            use_case: $use_case,
            capability: $cap,
            input_schema: schema::<$dto>(),
        }
    };
}

/// Human-only actions can never be delegated to an AgentHost, even with a grant.
pub const HUMAN_ONLY_TOOLS: &[&str] = &["di_verify_observation", "dp_approve_changeset"];

pub const FORBIDDEN_TOOLS: &[&str] = &[
    "di_scrape_site",
    "di_bulk_download",
    "di_bypass_auth",
    "di_run_arbitrary_sql",
    "di_execute_shell",
    "dp_execute_code",
    "dp_execute_arbitrary_code",
];

pub fn catalog() -> Vec<ToolSpec> {
    use Access::{ControlledWrite as W, Read as R};
    vec![
        tool!(
            "di_list_projects",
            "List projects the caller can read",
            R,
            "project.list",
            "project",
            dto::EmptyArgs
        ),
        tool!(
            "di_get_project",
            "Get one project by id",
            R,
            "project.get",
            "project",
            dto::ProjectArgs
        ),
        tool!(
            "di_get_design_brief",
            "Get the current design brief",
            R,
            "brief.get",
            "brief",
            dto::ProjectArgs
        ),
        tool!(
            "di_search_design",
            "Search indexed design assets with source-policy filtering",
            R,
            "design.search",
            "design",
            dto::SearchArgs
        ),
        tool!(
            "di_get_app",
            "Get one app from the design library",
            R,
            "design.get_app",
            "design",
            dto::EntityArgs
        ),
        tool!(
            "di_get_screen",
            "Get one screen from the design library",
            R,
            "design.get_screen",
            "design",
            dto::EntityArgs
        ),
        tool!(
            "di_get_flow",
            "Get one flow from the design library",
            R,
            "design.get_flow",
            "design",
            dto::EntityArgs
        ),
        tool!(
            "di_get_pattern",
            "Get one pattern from the design library",
            R,
            "design.get_pattern",
            "design",
            dto::EntityArgs
        ),
        tool!(
            "di_get_evidence",
            "List evidence for a project",
            R,
            "evidence.list",
            "evidence",
            dto::EvidenceArgs
        ),
        tool!(
            "di_get_analysis_task",
            "Get one analysis task",
            R,
            "analysis.get",
            "analysis",
            dto::EntityArgs
        ),
        tool!(
            "di_get_workflow_checkpoint",
            "Get a workflow checkpoint",
            R,
            "workflow.get_checkpoint",
            "workflow",
            dto::CheckpointArgs
        ),
        tool!(
            "di_get_review_issues",
            "List review issues for a project",
            R,
            "review.list",
            "review",
            dto::EvidenceArgs
        ),
        tool!(
            "di_get_handoff_manifest",
            "Get a historical handoff manifest",
            R,
            "handoff.get",
            "handoff",
            dto::HandoffArgs
        ),
        tool!(
            "di_create_project",
            "Create a project",
            W,
            "project.create",
            "project",
            dto::CreateProjectArgs
        ),
        tool!(
            "di_update_design_brief",
            "Update a design brief with optimistic versioning",
            W,
            "brief.update",
            "brief",
            dto::UpdateBriefArgs
        ),
        tool!(
            "di_import_user_assets",
            "Declare a user-selected import manifest",
            W,
            "import.declare",
            "import",
            dto::ImportArgs
        ),
        tool!(
            "di_create_analysis_task",
            "Submit an analysis task",
            W,
            "analysis.submit",
            "analysis",
            dto::AnalysisArgs
        ),
        tool!(
            "di_submit_analysis_result",
            "Submit a provider result for an analysis task",
            W,
            "analysis.submit_result",
            "analysis",
            dto::AnalysisArgs
        ),
        tool!(
            "di_verify_observation",
            "Record a human verification decision",
            W,
            "observation.verify",
            "observation",
            dto::VerifyArgs
        ),
        tool!(
            "di_save_design_decision",
            "Save a design decision",
            W,
            "decision.save",
            "decision",
            dto::DecisionArgs
        ),
        tool!(
            "di_lock_references",
            "Lock references with audit metadata",
            W,
            "reference.lock",
            "reference",
            dto::LockArgs
        ),
        tool!(
            "di_create_review_issue",
            "Create a review issue",
            W,
            "review.create",
            "review",
            dto::ReviewIssueArgs
        ),
        tool!(
            "di_update_workflow_checkpoint",
            "Update a workflow checkpoint with optimistic versioning",
            W,
            "workflow.update_checkpoint",
            "workflow",
            dto::CheckpointArgs
        ),
        tool!(
            "di_export_handoff",
            "Export a handoff bundle from a frozen baseline",
            W,
            "handoff.export",
            "handoff",
            dto::ExportHandoffArgs
        ),
        tool!(
            "dp_list_sessions",
            "List available Penpot sessions without exposing credentials",
            R,
            "penpot.sessions.list",
            "penpot.sessions",
            dto::EmptyArgs
        ),
        tool!(
            "dp_select_session",
            "Select the explicit Penpot session for subsequent operations",
            W,
            "penpot.sessions.select",
            "penpot.sessions",
            dto::SessionArgs
        ),
        tool!(
            "dp_get_capabilities",
            "Get the verified Penpot capability matrix for a session",
            R,
            "penpot.capabilities.get",
            "penpot.capabilities",
            dto::SessionArgs
        ),
        tool!(
            "dp_inspect_file",
            "Inspect a Penpot file read-only",
            R,
            "penpot.file.inspect",
            "penpot.file",
            dto::InspectFileArgs
        ),
        tool!(
            "dp_inspect_page",
            "Inspect a Penpot page read-only",
            R,
            "penpot.page.inspect",
            "penpot.file",
            dto::InspectPageArgs
        ),
        tool!(
            "dp_get_design_system",
            "Read Penpot design-system tokens and components",
            R,
            "penpot.design_system.get",
            "penpot.file",
            dto::DesignSystemArgs
        ),
        tool!(
            "dp_export_preview",
            "Export a preview image of a Penpot target",
            W,
            "penpot.preview.export",
            "penpot.file",
            dto::ExportPreviewArgs
        ),
        tool!(
            "dp_create_changeset",
            "Validate typed Penpot operations into a draft ChangeSet",
            W,
            "penpot.changeset.create",
            "penpot.changeset",
            dto::CreateChangeSetArgs
        ),
        tool!(
            "dp_get_changeset",
            "Read a Penpot ChangeSet and its apply state",
            R,
            "penpot.changeset.get",
            "penpot.changeset",
            dto::ChangeSetArgs
        ),
        tool!(
            "dp_approve_changeset",
            "Record human approval for an exact ChangeSet content hash",
            W,
            "penpot.changeset.approve",
            "penpot.changeset",
            dto::ApproveChangeSetArgs
        ),
        tool!(
            "dp_apply_changeset",
            "Apply an approved ChangeSet and read back each operation",
            W,
            "penpot.changeset.apply",
            "penpot.changeset",
            dto::ChangeSetArgs
        ),
        tool!(
            "dp_verify_changeset",
            "Verify an applied ChangeSet by readback comparison",
            W,
            "penpot.changeset.verify",
            "penpot.changeset",
            dto::ChangeSetArgs
        ),
        tool!(
            "dp_get_review_context",
            "Get Penpot review context linked to a review issue",
            R,
            "penpot.review_context.get",
            "penpot.review",
            dto::ReviewContextArgs
        ),
    ]
}

pub fn names() -> Vec<&'static str> {
    catalog().into_iter().map(|t| t.name).collect()
}

pub fn find(name: &str) -> Option<ToolSpec> {
    catalog().into_iter().find(|t| t.name == name)
}

/// Resource URI templates. Every URI is checked against the same grants as tools.
pub const RESOURCE_TEMPLATES: &[&str] = &[
    "di://projects/{id}/brief",
    "di://projects/{id}/research/{run_id}",
    "di://assets/{id}/metadata",
    "di://projects/{id}/handoff/{version}/manifest",
];

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResourceArgs {
    pub project_id: Option<String>,
    pub asset_id: Option<String>,
}
