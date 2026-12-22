use chrono::Utc;
use di_application::{AppError, Application, Clock, FixedClock};
use di_domain::{
    AssetId, Grant, GrantId, OperationFlags, OriginKind, PolicySnapshotId, PolicyStatus,
    Sha256Digest, SourceId, SourcePolicy, SubjectType,
};
use di_mcp::ToolExecutor;
use di_mcp::{catalog, Caller, McpServer, TransportAuth};
use di_storage::{AssetRow, SqliteStore};
use serde_json::{Map, Value};
use std::path::Path;

struct GivenClock(FixedClock);
impl Clock for GivenClock {
    fn now(&self) -> chrono::DateTime<Utc> {
        self.0.now()
    }
}

struct EchoExecutor;
impl ToolExecutor for EchoExecutor {
    fn execute(&self, use_case: &str, _caller: &Caller, args: Value) -> Result<Value, AppError> {
        if use_case == "design.search" {
            return Ok(serde_json::json!({
                "use_case": use_case,
                "assets": [
                    {"asset_id": "asset-allowed"},
                    {"asset_id": "asset-denied"}
                ]
            }));
        }
        Ok(serde_json::json!({"use_case": use_case, "args": args}))
    }
}

fn store() -> SqliteStore {
    SqliteStore::open_in_memory(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/design-intelligence-workbench/database/migrations"),
    )
    .expect("store opens")
}

fn grant(store: &SqliteStore, capability: &str, action: &str, scope: &str) {
    let id = format!("g-{capability}-{action}");
    store
        .insert_grant(
            &Grant {
                id: GrantId::parse(id).expect("valid grant id"),
                subject_type: SubjectType::AgentHost,
                subject_id: "agent-1".into(),
                capability: capability.into(),
                resource_scope: scope.into(),
                action: action.into(),
                expires_at: None,
                revoked_at: None,
            },
            "owner",
            Utc::now(),
        )
        .expect("grant inserted");
}

fn caller() -> Caller {
    Caller {
        subject_type: SubjectType::AgentHost,
        subject_id: "agent-1".into(),
    }
}

fn server(store: SqliteStore) -> McpServer<SqliteStore, EchoExecutor> {
    let now = Utc::now();
    let app = Application::new(store, Box::new(GivenClock(FixedClock(now))));
    McpServer::new(app, EchoExecutor, caller())
}

#[test]
fn rmcp_tool_contract_tests() {
    let names = catalog::names();
    assert_eq!(names.len(), 37);
    assert_eq!(names.iter().filter(|n| n.starts_with("di_")).count(), 24);
    assert_eq!(names.iter().filter(|n| n.starts_with("dp_")).count(), 13);
    let all = catalog::catalog();
    let reads = all
        .iter()
        .filter(|s| s.access == di_mcp::Access::Read)
        .count();
    assert_eq!(reads, 20);
    assert_eq!(all.len() - reads, 17);
    for spec in &all {
        assert_eq!(
            spec.input_schema["type"], "object",
            "{} has an object schema",
            spec.name
        );
        assert!(
            !spec.use_case.is_empty(),
            "{} maps to a use case",
            spec.name
        );
        for forbidden in catalog::FORBIDDEN_TOOLS {
            assert_ne!(spec.name, *forbidden);
        }
    }
    // Tool input schemas are generated from Rust DTOs with schemars, the same
    // source used for the committed DTO schema snapshots.
    let create = catalog::find("di_create_project").unwrap();
    let props = create.input_schema["properties"].as_object().unwrap();
    assert!(props.contains_key("name"));
    assert!(props.contains_key("platforms"));
    assert_eq!(create.input_schema["additionalProperties"], false);
    // Tools visible to an unprivileged caller are filtered, never silently granted.
    let s = server(store());
    assert_eq!(
        s.call("di_list_projects", Map::new()).unwrap_err().code(),
        "FORBIDDEN"
    );
    assert_eq!(
        s.call("di_scrape_site", Map::new()).unwrap_err().code(),
        "FORBIDDEN"
    );
}

#[test]
fn unauthorized_call_tests() {
    let st = store();
    grant(&st, "project", "project.list", "*");
    let s = server(st);
    let ok = s
        .call("di_list_projects", Map::new())
        .expect("granted read");
    assert_eq!(ok["use_case"], "project.list");
    // A granted read capability does not authorize a controlled write.
    let mut args = Map::new();
    args.insert("name".into(), Value::String("demo".into()));
    assert_eq!(
        s.call("di_create_project", args).unwrap_err().code(),
        "FORBIDDEN"
    );
}

#[test]
fn source_policy_filtering() {
    let st = store();
    grant(&st, "design", "design.search", "*");
    grant(&st, "brief", "resource.read", "brief");
    grant(&st, "asset.read", "display", "*");
    let now = Utc::now();
    let sid = SourceId::parse("source-1").unwrap();
    st.insert_source(&sid, "Source", "folder", "reference", now)
        .unwrap();
    let allowed_policy = SourcePolicy {
        id: PolicySnapshotId::parse("policy-allowed").unwrap(),
        source_id: sid.clone(),
        version: "v1".into(),
        origin: OriginKind::AuthorizedExternal,
        status: PolicyStatus::Active,
        permissions: OperationFlags {
            can_display: true,
            ..Default::default()
        },
        expires_at: None,
        revoked_at: None,
    };
    let denied_policy = SourcePolicy {
        id: PolicySnapshotId::parse("policy-denied").unwrap(),
        source_id: sid.clone(),
        version: "v1".into(),
        origin: OriginKind::AuthorizedExternal,
        status: PolicyStatus::Revoked,
        permissions: OperationFlags {
            can_display: true,
            ..Default::default()
        },
        expires_at: None,
        revoked_at: Some(now),
    };
    st.insert_policy(&allowed_policy).unwrap();
    st.insert_policy(&denied_policy).unwrap();
    for (id, policy, digest) in [
        ("asset-allowed", &allowed_policy, "a"),
        ("asset-denied", &denied_policy, "b"),
    ] {
        st.insert_asset(&AssetRow {
            id: AssetId::parse(id).unwrap(),
            sha256: Sha256Digest::parse(digest.repeat(64)).unwrap(),
            relative_path: format!("{id}.png"),
            mime_type: "image/png".into(),
            size_bytes: 1,
            origin_kind: OriginKind::AuthorizedExternal,
            policy_snapshot_id: Some(policy.id.clone()),
            retention_until: None,
            policy_invalidated_at: None,
            rights_state: "active".into(),
            source_id: Some(sid.clone()),
            created_at: now,
        })
        .unwrap();
    }
    let s = server(st);
    let mut args = Map::new();
    args.insert("text".into(), Value::String("hello".into()));
    let result = s.call("di_search_design", args).expect("granted search");
    assert_eq!(result["use_case"], "design.search");
    let assets = result["assets"].as_array().unwrap();
    assert_eq!(assets.len(), 1, "revoked source is filtered out");
    assert_eq!(assets[0]["asset_id"], "asset-allowed");
    // Resource visibility follows grants: an ungranted handoff URI is not listed.
    let visible = s.visible_resources();
    assert!(visible.iter().any(|u| u.contains("brief")));
    assert!(!visible.iter().any(|u| u.contains("handoff")));
}

#[test]
fn evidence_and_review_args_require_project_id() {
    let st = store();
    grant(&st, "evidence", "evidence.list", "*");
    grant(&st, "review", "review.list", "*");
    let s = server(st);
    assert_eq!(
        s.call("di_get_evidence", Map::new()).unwrap_err().code(),
        "VALIDATION_ERROR"
    );
    assert_eq!(
        s.call("di_get_review_issues", Map::new())
            .unwrap_err()
            .code(),
        "VALIDATION_ERROR"
    );
    let mut args = Map::new();
    args.insert("project_id".into(), Value::String("prj-1".into()));
    let evidence = s.call("di_get_evidence", args.clone()).unwrap();
    assert_eq!(evidence["use_case"], "evidence.list");
    assert_eq!(evidence["args"]["project_id"], "prj-1");
    let review = s.call("di_get_review_issues", args).unwrap();
    assert_eq!(review["use_case"], "review.list");
}

#[test]
fn resource_read_uses_concrete_uri_and_executor() {
    let st = store();
    grant(&st, "brief", "resource.read", "brief");
    let s = server(st);
    let value = s
        .read_resource("di://projects/prj-1/brief")
        .expect("granted brief resource");
    assert_eq!(value["use_case"], "brief.get");
    assert_eq!(value["args"]["resource_uri"], "di://projects/prj-1/brief");
    assert_eq!(
        s.read_resource("di://projects/prj-1/handoff/v1/manifest")
            .unwrap_err()
            .code(),
        "FORBIDDEN"
    );
}

#[test]
fn transport_auth_tests() {
    let auth = TransportAuth::new("correct-token", true);
    assert!(auth.authenticate("correct-token", true).is_ok());
    assert_eq!(
        auth.authenticate("wrong-token", true).unwrap_err().code(),
        "FORBIDDEN"
    );
    assert_eq!(
        auth.authenticate("correct-token", false)
            .unwrap_err()
            .code(),
        "FORBIDDEN"
    );
    let remote = TransportAuth::new("token", false);
    assert!(remote.authenticate("token", false).is_ok());
}

#[test]
fn penpot_gateway_tools_are_exposed_and_authorized() {
    for name in [
        "dp_list_sessions",
        "dp_select_session",
        "dp_get_capabilities",
        "dp_inspect_file",
        "dp_inspect_page",
        "dp_get_design_system",
        "dp_export_preview",
        "dp_create_changeset",
        "dp_get_changeset",
        "dp_approve_changeset",
        "dp_apply_changeset",
        "dp_verify_changeset",
        "dp_get_review_context",
    ] {
        assert!(catalog::find(name).is_some(), "missing {name}");
    }
    assert!(catalog::find("dp_execute_code").is_none());
    assert!(catalog::find("dp_execute_arbitrary_code").is_none());
    let spec = catalog::find("dp_inspect_page").unwrap();
    assert_eq!(spec.input_schema["additionalProperties"], false);
    assert!(spec.input_schema["properties"]
        .as_object()
        .unwrap()
        .contains_key("page_ref"));
    assert!(spec.input_schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "session_ref"));

    let st = store();
    grant(&st, "penpot.file", "penpot.page.inspect", "*");
    let s = server(st);
    let mut args = Map::new();
    args.insert("session_ref".into(), Value::String("session-1".into()));
    args.insert("page_ref".into(), Value::String("page-1".into()));
    let result = s.call("dp_inspect_page", args.clone()).unwrap();
    assert_eq!(result["use_case"], "penpot.page.inspect");
    assert_eq!(result["args"]["page_ref"], "page-1");

    let mut missing = Map::new();
    missing.insert("session_ref".into(), Value::String("session-1".into()));
    assert_eq!(
        s.call("dp_inspect_page", missing).unwrap_err().code(),
        "VALIDATION_ERROR"
    );
    assert_eq!(
        s.call("dp_apply_changeset", args).unwrap_err().code(),
        "FORBIDDEN"
    );
}

#[test]
fn human_only_tools_cannot_be_called_or_seen_by_agents() {
    let st = store();
    grant(&st, "observation", "observation.verify", "*");
    grant(&st, "penpot.changeset", "penpot.changeset.approve", "*");
    let s = server(st);
    let mut verify = Map::new();
    verify.insert("observation_id".into(), Value::String("obs-1".into()));
    verify.insert("verifier".into(), Value::String("agent-1".into()));
    verify.insert("decision".into(), Value::String("confirmed".into()));
    verify.insert("rationale".into(), Value::String("ok".into()));
    assert_eq!(
        s.call("di_verify_observation", verify).unwrap_err().code(),
        "FORBIDDEN"
    );
    let mut approve = Map::new();
    approve.insert("changeset_id".into(), Value::String("cs-1".into()));
    approve.insert("approval_context".into(), Value::String("self".into()));
    assert_eq!(
        s.call("dp_approve_changeset", approve).unwrap_err().code(),
        "FORBIDDEN"
    );
}

#[test]
fn tool_authorization_is_scoped_to_the_concrete_resource() {
    let st = store();
    grant(&st, "project", "project.get", "prj-1");
    let s = server(st);
    let mut allowed = Map::new();
    allowed.insert("project_id".into(), Value::String("prj-1".into()));
    assert_eq!(
        s.call("di_get_project", allowed).unwrap()["use_case"],
        "project.get"
    );
    let mut denied = Map::new();
    denied.insert("project_id".into(), Value::String("prj-2".into()));
    assert_eq!(
        s.call("di_get_project", denied).unwrap_err().code(),
        "FORBIDDEN"
    );
}
