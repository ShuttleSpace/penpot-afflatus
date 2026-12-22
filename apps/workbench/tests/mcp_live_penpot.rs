#![cfg(feature = "mcp")]
//! Full production MCP Penpot path: inspect -> compile change set -> human approve ->
//! apply over the live plugin bridge -> read-back verify. Requires an explicit live target:
//! `DIW_LIVE_PENPOT=1`, `DIW_PENPOT_BRIDGE_ARGV` (JSON argv) and the DIW_PENPOT_* session vars.
use di_domain::SubjectType;
use di_mcp::{dispatch, Caller};
use di_workbench::mcp_executor::{PenpotRuntime, WorkbenchToolExecutor};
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
    let spec = di_mcp::find(name).expect("tool");
    let map: Map<String, Value> = args.as_object().expect("object").clone();
    dispatch(exec, &spec, caller, map)
}

#[test]
fn live_penpot_compile_approve_apply_verify_through_mcp_executor() {
    if std::env::var("DIW_LIVE_PENPOT").as_deref() != Ok("1") {
        eprintln!("SKIP: DIW_LIVE_PENPOT=1 not set; live Penpot apply not executed");
        return;
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let python = std::env::var("DIW_PYTHON")
        .unwrap_or_else(|_| root.join(".venv/bin/python").to_string_lossy().into_owned());
    let bridge = vec![
        python,
        root.join("tests/penpot/live_bridge.py")
            .to_string_lossy()
            .into_owned(),
    ];
    let file_ref = std::env::var("DIW_PENPOT_FILE_ID").unwrap_or_else(|_| {
        std::fs::read_to_string("/tmp/diw-penpot/phase5-file-id.txt")
            .expect("DIW_PENPOT_FILE_ID or /tmp/diw-penpot/phase5-file-id.txt")
            .trim()
            .to_string()
    });
    let page = std::env::var("DIW_PENPOT_PAGE").unwrap_or_else(|_| "DIW P5".into());
    let runtime = PenpotRuntime {
        session_id: "diw-live".into(),
        base_url: "http://localhost:9001".into(),
        file_ref: file_ref.clone(),
        project_ref: "project-live".into(),
        bridge_argv: bridge,
        page_name: Some(page.clone()),
        timeout_ms: 60_000,
    };
    let ws = Workspace::in_memory(&migrations_dir()).expect("workspace");
    let exec = WorkbenchToolExecutor::new(ws).with_penpot(runtime);
    let human = Caller {
        subject_type: SubjectType::HumanUser,
        subject_id: "human:owner".into(),
    };
    let agent = Caller {
        subject_type: SubjectType::AgentHost,
        subject_id: "agent:codex".into(),
    };

    let project = call(
        &exec,
        &human,
        "di_create_project",
        json!({"name": "Live Penpot Flow", "platforms": ["web"]}),
    )
    .expect("create project");
    let project_id = project["id"].as_str().unwrap().to_string();

    let raw = std::fs::read_to_string(
        root.join("docs/design-intelligence-workbench/examples/design-ir-minimal.example.json"),
    )
    .unwrap();
    let mut ir: Value = serde_json::from_str(&raw).unwrap();
    let pid = std::process::id();
    let frame_id = format!("mcp-live-frame-{pid}");
    let rect_id = format!("mcp-live-rect-{pid}");
    ir["pages"][0]["root"]["node_id"] = json!(frame_id);
    ir["pages"][0]["root"]["name"] = json!(format!("MCP Live Frame {pid}"));
    ir["pages"][0]["root"]["geometry"] =
        json!({"x": 0.0, "y": 0.0, "width": 120.0, "height": 80.0});
    let child = &mut ir["pages"][0]["root"]["children"][0];
    child["node_id"] = json!(rect_id);
    child["kind"] = json!("rectangle");
    child["name"] = json!(format!("MCP Live Rect {pid}"));
    child["geometry"] = json!({"x": 10.0, "y": 10.0, "width": 40.0, "height": 20.0});
    child["text_content"] = Value::Null;
    child["children"] = json!([]);
    ir["pages"][0]["root"]["children"] = json!([child.clone()]);

    let created = call(
        &exec,
        &agent,
        "dp_create_changeset",
        json!({
            "input": {
                "project_id": project_id,
                "penpot_link_id": "pl-live",
                "design_ir": ir,
                "ownership": { frame_id.clone(): "engine", rect_id.clone(): "engine" }
            },
            "idempotency_key": format!("chg-live-{pid}")
        }),
    )
    .expect("create changeset");
    let changeset_id = created["change_set"]["id"].as_str().unwrap().to_string();
    assert!(
        created["change_set"]["operations"]
            .as_array()
            .unwrap()
            .len()
            >= 2
    );

    // Approval is human only.
    let denied = call(
        &exec,
        &agent,
        "dp_approve_changeset",
        json!({
            "changeset_id": changeset_id,
            "approval_context": {"approver": "human:owner", "confirmed": true}
        }),
    );
    assert!(denied.is_err());
    call(
        &exec,
        &human,
        "dp_approve_changeset",
        json!({
            "changeset_id": changeset_id,
            "approval_context": {"approver": "human:owner", "confirmed": true}
        }),
    )
    .expect("approve");

    let report = call(
        &exec,
        &human,
        "dp_apply_changeset",
        json!({"changeset_id": changeset_id}),
    )
    .expect("apply live");
    let status = report["change_set"]["status"].as_str().unwrap_or("");
    assert_eq!(status, "applied", "unexpected apply status: {report}");
    for outcome in report["outcomes"].as_array().unwrap() {
        assert_eq!(
            outcome["status"], "succeeded",
            "operation outcome: {outcome}"
        );
    }
    let verified = call(
        &exec,
        &human,
        "dp_verify_changeset",
        json!({"changeset_id": changeset_id}),
    )
    .expect("verify live");
    assert_eq!(verified["change_set"]["status"], "verified");
    let page_check = call(
        &exec,
        &human,
        "dp_inspect_page",
        json!({
            "session_ref": "diw-live", "page_ref": page
        }),
    )
    .expect("inspect page");
    let shapes = page_check["shapes"].as_array().unwrap();
    assert!(
        shapes.iter().any(|s| s["node_id"] == json!(frame_id)),
        "frame not read back"
    );
    eprintln!(
        "LIVE apply verified change set {changeset_id} with {} shapes",
        shapes.len()
    );
}
