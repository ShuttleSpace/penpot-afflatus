#![cfg(feature = "mcp")]
use di_domain::SubjectType;
use di_mcp::{dispatch, Caller, ToolExecutor};
use di_workbench::mcp_executor::WorkbenchToolExecutor;
use di_workbench::phase2::Workspace;
use serde_json::{json, Map, Value};
use std::path::PathBuf;

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}
fn call(
    exec: &WorkbenchToolExecutor,
    caller: &Caller,
    name: &str,
    args: Value,
) -> Result<Value, di_application::AppError> {
    let spec = di_mcp::find(name).expect("tool in catalog");
    let map: Map<String, Value> = args.as_object().expect("args object").clone();
    dispatch(exec, &spec, caller, map)
}

#[test]
fn production_executor_persists_and_enforces_human_approval() {
    let ws = Workspace::in_memory(&migrations_dir()).expect("workspace");
    let exec = WorkbenchToolExecutor::new(ws);
    let human = Caller {
        subject_type: SubjectType::HumanUser,
        subject_id: "human:owner".into(),
    };
    let agent = Caller {
        subject_type: SubjectType::AgentHost,
        subject_id: "agent:codex".into(),
    };

    let created = call(
        &exec,
        &human,
        "di_create_project",
        json!({"name": "MCP Project", "platforms": ["web"]}),
    )
    .expect("create");
    let project_id = created["id"].as_str().expect("project id").to_string();
    let listed = call(&exec, &human, "di_list_projects", json!({})).expect("list");
    assert!(listed
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == project_id));

    let brief = call(&exec, &human, "di_update_design_brief", json!({
        "project_id": project_id, "expected_version": 0,
        "content": {"facts": ["Card must use 8px radius"], "assumptions": [], "unknowns": ["Motion"]}
    })).expect("brief");
    assert_eq!(brief["version"], 1);
    assert_eq!(brief["facts"][0], "Card must use 8px radius");
    let fetched = call(
        &exec,
        &human,
        "di_get_design_brief",
        json!({"project_id": project_id}),
    )
    .expect("get brief");
    assert_eq!(fetched["facts"][0], "Card must use 8px radius");

    let decision = call(&exec, &human, "di_save_design_decision", json!({
        "project_id": project_id, "title": "Radius", "decision": "Use 8px", "rationale": "Matches reference"
    })).expect("decision");
    assert!(decision["id"].as_str().unwrap().starts_with("dec-"));

    let review = call(
        &exec,
        &human,
        "di_create_review_issue",
        json!({
            "project_id": project_id, "title": "Header spacing", "original_feedback": "Too tight",
            "acceptance_criteria": ["Header gap >= 16"]
        }),
    )
    .expect("review");
    assert_eq!(review["status"], "open");
    let reviews = call(
        &exec,
        &human,
        "di_get_review_issues",
        json!({"project_id": project_id}),
    )
    .expect("reviews");
    assert_eq!(reviews.as_array().unwrap().len(), 1);

    // Seed a workflow run through storage, then exercise optimistic checkpoint updates.
    {
        let conn = exec_workspace_store(&exec).conn();
        conn.execute(
            "INSERT INTO workflow_runs(id, project_id, workflow_type, current_stage, status, context_version, checkpoint_json, created_at, updated_at)
             VALUES ('wf-1', ?1, 'design', 'intake', 'active', 1, '{}', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
            rusqlite::params![project_id],
        ).unwrap();
    }
    let cp = call(
        &exec,
        &human,
        "di_get_workflow_checkpoint",
        json!({
            "project_id": project_id, "run_id": "wf-1", "checkpoint": {}, "expected_version": 1
        }),
    )
    .expect("get checkpoint");
    assert_eq!(cp["version"], 1);
    let updated = call(&exec, &human, "di_update_workflow_checkpoint", json!({
        "project_id": project_id, "run_id": "wf-1", "checkpoint": {"step": "research"}, "expected_version": 1
    })).expect("update checkpoint");
    assert_eq!(updated["version"], 2);
    assert_eq!(updated["checkpoint"]["step"], "research");
    let conflict = call(
        &exec,
        &human,
        "di_update_workflow_checkpoint",
        json!({
            "project_id": project_id, "run_id": "wf-1", "checkpoint": {}, "expected_version": 1
        }),
    );
    assert!(conflict.is_err());

    // Agent callers cannot approve Penpot change sets even if they reach the executor directly.
    let denied = exec.execute(
        "penpot.changeset.approve",
        &agent,
        json!({
            "changeset_id": "chg-x", "approval_context": {"paid": true}
        }),
    );
    assert!(denied.is_err());
    let sessions = call(&exec, &human, "dp_list_sessions", json!({})).expect("sessions");
    assert!(sessions["sessions"].as_array().unwrap().is_empty());
}

fn exec_workspace_store(_exec: &WorkbenchToolExecutor) -> &di_storage::SqliteStore {
    // The executor owns its workspace; tests seed workflow rows via a small accessor added below.
    _exec.workspace_store_for_test()
}
