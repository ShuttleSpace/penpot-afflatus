//! Tool dispatch. The transport holds no business policy: it validates the DTO,
//! checks the catalog and grants, then delegates to a host-provided Application facade.
use crate::auth::Caller;
use crate::catalog::ToolSpec;
use di_application::AppError;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

pub trait ToolExecutor: Send + Sync {
    /// `use_case` is the Application use-case name recorded in the tool catalog.
    fn execute(
        &self,
        use_case: &str,
        caller: &Caller,
        args: Value,
    ) -> Result<Value, AppError>;
}

/// Validate tool arguments against the exact DTO used to publish the schema.
pub fn validate_args<T: DeserializeOwned>(args: &Map<String, Value>) -> Result<Value, AppError> {
    let value = Value::Object(args.clone());
    serde_json::from_value::<T>(value.clone())
        .map_err(|e| AppError::Validation(format!("invalid tool arguments: {e}")))?;
    Ok(value)
}

pub fn empty_args() -> Map<String, Value> {
    Map::new()
}

/// Dispatch one tool call. Returns the structured result from the Application facade.
pub fn dispatch<E: ToolExecutor>(
    executor: &E,
    spec: &ToolSpec,
    caller: &Caller,
    args: Map<String, Value>,
) -> Result<Value, AppError> {
    let payload = match spec.name {
        "di_list_projects" | "di_get_review_issues" | "di_get_evidence" => {
            validate_args::<crate::dto::EmptyArgs>(&args)?
        }
        "di_get_project" | "di_get_design_brief" => validate_args::<crate::dto::ProjectArgs>(&args)?,
        "di_create_project" => validate_args::<crate::dto::CreateProjectArgs>(&args)?,
        "di_update_design_brief" => validate_args::<crate::dto::UpdateBriefArgs>(&args)?,
        "di_search_design" => validate_args::<crate::dto::SearchArgs>(&args)?,
        "di_get_app" | "di_get_screen" | "di_get_flow" | "di_get_pattern" | "di_get_analysis_task" => {
            validate_args::<crate::dto::EntityArgs>(&args)?
        }
        "di_get_asset" | "di_get_asset_metadata" => validate_args::<crate::dto::AssetArgs>(&args)?,
        "di_get_workflow_checkpoint" | "di_update_workflow_checkpoint" => {
            validate_args::<crate::dto::CheckpointArgs>(&args)?
        }
        "di_get_handoff_manifest" => validate_args::<crate::dto::HandoffArgs>(&args)?,
        "di_import_user_assets" => validate_args::<crate::dto::ImportArgs>(&args)?,
        "di_create_analysis_task" | "di_submit_analysis_result" => {
            validate_args::<crate::dto::AnalysisArgs>(&args)?
        }
        "di_verify_observation" => validate_args::<crate::dto::VerifyArgs>(&args)?,
        "di_save_design_decision" => validate_args::<crate::dto::DecisionArgs>(&args)?,
        "di_lock_references" => validate_args::<crate::dto::LockArgs>(&args)?,
        "di_create_review_issue" => validate_args::<crate::dto::ReviewIssueArgs>(&args)?,
        "di_export_handoff" => validate_args::<crate::dto::ExportHandoffArgs>(&args)?,
        other => return Err(AppError::Validation(format!("unmapped tool {other}"))),
    };
    executor.execute(spec.use_case, caller, payload)
}
