use chrono::Utc;
use di_application::{AppError, Application, Clock, FixedClock};
use di_mcp::ToolExecutor;
use di_domain::{
    AssetId, Grant, GrantId, OperationFlags, OriginKind, PolicySnapshotId, PolicyStatus,
    Sha256Digest, SourceId, SourcePolicy, SubjectType,
};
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
    Caller { subject_type: SubjectType::AgentHost, subject_id: "agent-1".into() }
}

fn server(store: SqliteStore) -> McpServer<SqliteStore, EchoExecutor> {
    let now = Utc::now();
    let app = Application::new(store, Box::new(GivenClock(FixedClock(now))));
    McpServer::new(app, EchoExecutor, caller())
}

#[test]
fn rmcp_tool_contract_tests() {
    let names = catalog::names();
    assert_eq!(names.len(), 24);
    assert_eq!(names.iter().filter(|n| n.starts_with("di_")).count(), 24);
    let all = catalog::catalog();
    let reads = all.iter().filter(|s| s.access == di_mcp::Access::Read).count();
    assert_eq!(reads, 13);
    assert_eq!(all.len() - reads, 11);
    for spec in &all {
        assert_eq!(spec.input_schema["type"], "object", "{} has an object schema", spec.name);
        assert!(!spec.use_case.is_empty(), "{} maps to a use case", spec.name);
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
    assert_eq!(s.call("di_list_projects", Map::new()).unwrap_err().code(), "FORBIDDEN");
    assert_eq!(s.call("di_scrape_site", Map::new()).unwrap_err().code(), "FORBIDDEN");
}

#[test]
fn unauthorized_call_tests() {
    let st = store();
    grant(&st, "project", "project.list", "*");
    let s = server(st);
    let ok = s.call("di_list_projects", Map::new()).expect("granted read");
    assert_eq!(ok["use_case"], "project.list");
    // A granted read capability does not authorize a controlled write.
    let mut args = Map::new();
    args.insert("name".into(), Value::String("demo".into()));
    assert_eq!(s.call("di_create_project", args).unwrap_err().code(), "FORBIDDEN");
}

#[test]
fn source_policy_filtering() {
    let st = store();
    grant(&st, "design", "design.search", "*");
    grant(&st, "brief", "resource.read", "brief");
    grant(&st, "asset.read", "display", "*");
    let now = Utc::now();
    let sid = SourceId::parse("source-1").unwrap();
    st.insert_source(&sid, "Source", "folder", "reference", now).unwrap();
    let allowed_policy = SourcePolicy {
        id: PolicySnapshotId::parse("policy-allowed").unwrap(),
        source_id: sid.clone(),
        version: "v1".into(),
        origin: OriginKind::AuthorizedExternal,
        status: PolicyStatus::Active,
        permissions: OperationFlags { can_display: true, ..Default::default() },
        expires_at: None,
        revoked_at: None,
    };
    let denied_policy = SourcePolicy {
        id: PolicySnapshotId::parse("policy-denied").unwrap(),
        source_id: sid.clone(),
        version: "v1".into(),
        origin: OriginKind::AuthorizedExternal,
        status: PolicyStatus::Revoked,
        permissions: OperationFlags { can_display: true, ..Default::default() },
        expires_at: None,
        revoked_at: Some(now),
    };
    st.insert_policy(&allowed_policy).unwrap();
    st.insert_policy(&denied_policy).unwrap();
    for (id, policy, digest) in [("asset-allowed", &allowed_policy, "a"), ("asset-denied", &denied_policy, "b")] {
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
        }).unwrap();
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
fn transport_auth_tests() {
    let auth = TransportAuth::new("correct-token", true);
    assert!(auth.authenticate("correct-token", true).is_ok());
    assert_eq!(auth.authenticate("wrong-token", true).unwrap_err().code(), "FORBIDDEN");
    assert_eq!(
        auth.authenticate("correct-token", false).unwrap_err().code(),
        "FORBIDDEN"
    );
    let remote = TransportAuth::new("token", false);
    assert!(remote.authenticate("token", false).is_ok());
}
