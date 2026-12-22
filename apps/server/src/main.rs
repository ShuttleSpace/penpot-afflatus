//! Loopback REST + static web host for the Design Intelligence Workbench.
//! All behavior delegates to the production MCP ToolExecutor / Workspace facade; routes hold no
//! domain policy. The server binds to 127.0.0.1 by default and never exposes secrets.
use axum::extract::{Path, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use di_application::AppError;
use di_domain::ProjectId;
use di_mcp::auth::Caller;
use di_mcp::dispatch;
use di_workbench::competitor::CompetitorExtractionRequest;
use di_workbench::extraction_provider::ExtractionProviderSettingsInput;
use di_workbench::penpot_settings::{detect_penpot_service, PenpotConnectionSettingsInput};
use di_workbench::mcp_executor::WorkbenchToolExecutor;
use di_workbench::phase2::Workspace;
use serde_json::{json, Map, Value};
use std::net::SocketAddr;
use std::path::{Path as FsPath, PathBuf};
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
struct ServerState {
    exec: Arc<WorkbenchToolExecutor>,
    asset_dir: PathBuf,
    asset_namespace: String,
}

type Shared = Arc<ServerState>;

struct Config {
    data_dir: PathBuf,
    migrations_dir: PathBuf,
    web_dir: PathBuf,
    bind: SocketAddr,
    asset_dir: PathBuf,
    asset_namespace: String,
}

fn arg_or_env(flag: &str, env_key: &str, default: impl Into<String>) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
        .or_else(|| std::env::var(env_key).ok())
        .unwrap_or_else(|| default.into())
}

fn load_config() -> Config {
    let data_dir = PathBuf::from(arg_or_env("--data-dir", "DIW_DATA_DIR", "./diw-data"));
    let migrations_dir = PathBuf::from(arg_or_env(
        "--migrations",
        "DIW_MIGRATIONS",
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/design-intelligence-workbench/database/migrations"
        ),
    ));
    let web_dir = PathBuf::from(arg_or_env(
        "--web-dir",
        "DIW_WEB_DIR",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/dist"),
    ));
    let bind: SocketAddr = arg_or_env("--bind", "DIW_BIND", "127.0.0.1:4317")
        .parse()
        .expect("DIW_BIND must be host:port");
    let asset_dir = PathBuf::from(arg_or_env(
        "--asset-dir",
        "DIW_ASSET_ROOT",
        data_dir.join("assets").to_string_lossy().to_string(),
    ));
    let asset_namespace = arg_or_env(
        "--asset-namespace",
        "DIW_ASSET_NAMESPACE",
        "competitor-library",
    );
    Config {
        data_dir,
        migrations_dir,
        web_dir,
        bind,
        asset_dir,
        asset_namespace,
    }
}

fn human_caller() -> Caller {
    Caller {
        subject_type: di_domain::SubjectType::HumanUser,
        subject_id: "human:web-workbench".into(),
    }
}

fn meta() -> Value {
    json!({
        "api_version": "1.0",
        "request_id": format!("web-{}", chrono::Utc::now().timestamp_millis()),
    })
}

fn ok(data: Value) -> Json<Value> {
    Json(json!({"data": data, "meta": meta()}))
}

fn error_response(err: AppError) -> Response {
    let (status, retryable) = match &err {
        AppError::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, false),
        AppError::NotFound(_) => (StatusCode::NOT_FOUND, false),
        AppError::Forbidden(_) => (StatusCode::FORBIDDEN, false),
        AppError::PolicyBlocked(_) => (StatusCode::CONFLICT, false),
        AppError::Conflict(_) => (StatusCode::CONFLICT, false),
        AppError::Storage(_) => (StatusCode::INTERNAL_SERVER_ERROR, true),
        AppError::Provider(_) => (StatusCode::BAD_GATEWAY, true),
    };
    (
        status,
        Json(json!({
            "error": {
                "code": err.code(),
                "message": err.to_string(),
                "retryable": retryable,
            },
            "meta": meta(),
        })),
    )
        .into_response()
}

async fn health(State(state): State<Shared>) -> Json<Value> {
    let exec = &state.exec;
    ok(json!({
        "status": "ok",
        "penpot_configured": exec.penpot_configured(),
        "handoff_configured": exec.handoff_configured(),
        "competitor_asset_namespace": state.asset_namespace,
        "tools": di_mcp::catalog::names().len(),
    }))
}

async fn catalog() -> Json<Value> {
    let tools: Vec<Value> = di_mcp::catalog::catalog()
        .into_iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "use_case": t.use_case,
                "capability": t.capability,
                "access": format!("{:?}", t.access).to_lowercase(),
            })
        })
        .collect();
    ok(json!({"tools": tools}))
}

async fn call_tool(
    State(state): State<Shared>,
    Path(tool): Path<String>,
    body: Option<Json<Value>>,
) -> Response {
    let exec = &state.exec;
    let Some(spec) = di_mcp::find(&tool) else {
        return error_response(AppError::NotFound(format!("tool {tool}")));
    };
    let args = body
        .map(|Json(v)| v)
        .unwrap_or_else(|| Value::Object(Map::new()));
    let Some(map) = args.as_object() else {
        return error_response(AppError::Validation(
            "request body must be an object".into(),
        ));
    };
    match dispatch(exec.as_ref(), &spec, &human_caller(), map.clone()) {
        Ok(data) => ok(data).into_response(),
        Err(e) => error_response(e),
    }
}

async fn list_handoffs(State(state): State<Shared>, Path(project_id): Path<String>) -> Response {
    let exec = &state.exec;
    let Ok(pid) = ProjectId::parse(&project_id) else {
        return error_response(AppError::Validation("invalid project id".into()));
    };
    match exec.workspace().list_handoffs(&pid) {
        Ok(items) => ok(Value::Array(items)).into_response(),
        Err(e) => error_response(e),
    }
}

async fn create_project(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let exec = &state.exec;
    let name = body.get("name").and_then(|v| v.as_str()).unwrap_or("");
    match exec.workspace().create_project(name) {
        Ok(p) => ok(json!({
            "id": p.id.as_str(), "name": p.name, "status": p.status.as_str(),
            "version": p.version, "created_at": p.created_at, "updated_at": p.updated_at
        }))
        .into_response(),
        Err(e) => error_response(e),
    }
}

async fn project_bundle(State(state): State<Shared>, Path(project_id): Path<String>) -> Response {
    let exec = &state.exec;
    let Ok(pid) = ProjectId::parse(&project_id) else {
        return error_response(AppError::Validation("invalid project id".into()));
    };
    let project = match exec.workspace().get_project(&pid) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    let brief = match exec.workspace().get_brief(&pid) {
        Ok(b) => b,
        Err(e) => return error_response(e),
    };
    let reviews = match exec.workspace().list_review_issues(&pid) {
        Ok(r) => r,
        Err(e) => return error_response(e),
    };
    let handoffs = match exec.workspace().list_handoffs(&pid) {
        Ok(h) => h,
        Err(e) => return error_response(e),
    };
    ok(json!({
        "project": {
            "id": project.id.as_str(), "name": project.name, "status": project.status.as_str(),
            "version": project.version, "created_at": project.created_at, "updated_at": project.updated_at
        },
        "brief": brief.map(|b| json!({
            "project_id": b.project_id.as_str(), "facts": b.facts, "assumptions": b.assumptions,
            "unknowns": b.unknowns, "version": b.version, "updated_by": b.updated_by, "updated_at": b.updated_at
        })),
        "reviews": reviews,
        "handoffs": handoffs
    }))
    .into_response()
}

async fn save_brief(
    State(state): State<Shared>,
    Path(project_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let exec = &state.exec;
    let Ok(pid) = ProjectId::parse(&project_id) else {
        return error_response(AppError::Validation("invalid project id".into()));
    };
    let strings = |key: &str| -> Vec<String> {
        body.get(key)
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    let expected = body
        .get("expected_version")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);
    match exec.workspace().save_brief(
        &pid,
        &human_caller().subject_id,
        strings("facts"),
        strings("assumptions"),
        strings("unknowns"),
        expected,
    ) {
        Ok(b) => ok(json!({
            "project_id": b.project_id.as_str(), "facts": b.facts, "assumptions": b.assumptions,
            "unknowns": b.unknowns, "version": b.version, "updated_by": b.updated_by, "updated_at": b.updated_at
        }))
        .into_response(),
        Err(e) => error_response(e),
    }
}

async fn project_activity(State(state): State<Shared>, Path(project_id): Path<String>) -> Response {
    let exec = &state.exec;
    let Ok(pid) = ProjectId::parse(&project_id) else {
        return error_response(AppError::Validation("invalid project id".into()));
    };
    match exec.workspace().list_project_activity(&pid) {
        Ok(data) => ok(data).into_response(),
        Err(e) => error_response(e),
    }
}

async fn library_search(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let exec = &state.exec;
    let query = di_retrieval::LibraryQuery {
        entity_types: body
            .get("entity_types")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        text: body
            .get("text")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        sort: di_retrieval::LibrarySort::UpdatedDesc,
        ..Default::default()
    };
    let limit = body.get("limit").and_then(|v| v.as_u64()).unwrap_or(40) as usize;
    match exec.workspace().library_search(&query, None, limit) {
        Ok(page) => ok(json!({
            "items": page.items.iter().map(|r| json!({
                "entity_type": r.entity_type, "entity_id": r.entity_id, "title": r.title,
                "body": r.body, "tags": r.tags, "provenance": r.provenance,
                "rights_state": r.rights_state, "can_index_text": r.can_index_text,
                "confidence": r.confidence, "updated_at": r.updated_at
            })).collect::<Vec<_>>(),
            "next_cursor": page.next_cursor
        }))
        .into_response(),
        Err(e) => error_response(e),
    }
}

async fn library_detail(
    State(state): State<Shared>,
    Path((entity_type, entity_id)): Path<(String, String)>,
) -> Response {
    let exec = &state.exec;
    match exec.workspace().library_detail(&entity_type, &entity_id) {
        Ok(d) => ok(json!({
            "record": {
                "entity_type": d.record.entity_type, "entity_id": d.record.entity_id, "title": d.record.title,
                "body": d.record.body, "tags": d.record.tags, "provenance": d.record.provenance,
                "rights_state": d.record.rights_state, "confidence": d.record.confidence,
                "policy_snapshot_id": d.record.policy_snapshot_id, "updated_at": d.record.updated_at
            },
            "provenance": d.provenance, "rights_state": d.rights_state, "confidence": d.confidence
        }))
        .into_response(),
        Err(e) => error_response(e),
    }
}

async fn get_extraction_settings(State(state): State<Shared>) -> Response {
    match state.exec.workspace().get_extraction_settings() {
        Ok(settings) => ok(json!(settings)).into_response(),
        Err(error) => error_response(error),
    }
}

async fn save_extraction_settings(
    State(state): State<Shared>,
    Json(body): Json<Value>,
) -> Response {
    let input: ExtractionProviderSettingsInput = match serde_json::from_value(body) {
        Ok(input) => input,
        Err(error) => {
            return error_response(AppError::Validation(format!(
                "invalid extraction settings: {error}"
            )))
        }
    };
    match state.exec.workspace().save_extraction_settings(input) {
        Ok(settings) => ok(json!(settings)).into_response(),
        Err(error) => error_response(error),
    }
}

async fn extract_competitor(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let request: CompetitorExtractionRequest = match serde_json::from_value(body) {
        Ok(req) => req,
        Err(e) => {
            return error_response(AppError::Validation(format!(
                "invalid extraction payload: {e}"
            )));
        }
    };
    match state.exec.workspace().extract_competitor_screenshots(
        request,
        &state.asset_dir,
        &state.asset_namespace,
    ) {
        Ok(data) => ok(data).into_response(),
        Err(e) => error_response(e),
    }
}

async fn analyze_requirement(
    State(state): State<Shared>,
    Path(project_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pid) = ProjectId::parse(&project_id) else {
        return error_response(AppError::Validation("invalid project id".into()));
    };
    if let Err(e) = state.exec.workspace().get_project(&pid) {
        return error_response(e);
    }
    let input = body.get("input").and_then(|v| v.as_str()).unwrap_or("");
    let exec = state.exec.clone();
    let text = input.to_string();
    match tokio::task::spawn_blocking(move || exec.workspace().analyze_requirement_text(&text)).await {
        Ok(Ok(analysis)) => ok(json!(analysis)).into_response(),
        Ok(Err(e)) => error_response(e),
        Err(e) => error_response(AppError::Provider(format!("analysis task failed: {e}"))),
    }
}


async fn revise_requirement(
    State(state): State<Shared>,
    Path(project_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Ok(pid) = ProjectId::parse(&project_id) else {
        return error_response(AppError::Validation("invalid project id".into()));
    };
    if let Err(e) = state.exec.workspace().get_project(&pid) {
        return error_response(e);
    }
    let input = body.get("input").and_then(|v| v.as_str()).unwrap_or("").trim();
    let feedback = body.get("feedback").and_then(|v| v.as_str()).unwrap_or("").trim();
    if feedback.is_empty() {
        return error_response(AppError::Validation("feedback is required".into()));
    }
    let combined = format!(
        "现有需求说明：\n{input}\n\n评审反馈：\n{feedback}\n\n请结合反馈修订需求说明：保留仍然成立的内容，修正冲突处，并补充新的假设与待确认问题。"
    );
    let exec = state.exec.clone();
    match tokio::task::spawn_blocking(move || exec.workspace().analyze_requirement_text(&combined)).await {
        Ok(Ok(analysis)) => ok(json!(analysis)).into_response(),
        Ok(Err(e)) => error_response(e),
        Err(e) => error_response(AppError::Provider(format!("revision task failed: {e}"))),
    }
}

async fn get_penpot_settings(State(state): State<Shared>) -> Response {
    match state.exec.workspace().get_penpot_settings() {
        Ok(settings) => ok(json!({
            "configured": settings.configured || state.exec.penpot_configured(),
            "sessionId": settings.session_id,
            "baseUrl": settings.base_url,
            "fileRef": settings.file_ref,
            "projectRef": settings.project_ref,
            "bridgeArgv": settings.bridge_argv,
            "pageName": settings.page_name,
            "timeoutMs": settings.timeout_ms,
            "updatedAt": settings.updated_at,
            "hasEnvOverride": state.exec.penpot_configured() && settings.updated_at.is_none(),
        }))
        .into_response(),
        Err(e) => error_response(e),
    }
}

async fn save_penpot_settings(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let input: PenpotConnectionSettingsInput = match serde_json::from_value(body) {
        Ok(input) => input,
        Err(error) => {
            return error_response(AppError::Validation(format!(
                "invalid Penpot settings: {error}"
            )))
        }
    };
    match state.exec.workspace().save_penpot_settings(input) {
        Ok(settings) => ok(json!({
            "configured": settings.configured,
            "sessionId": settings.session_id,
            "baseUrl": settings.base_url,
            "fileRef": settings.file_ref,
            "projectRef": settings.project_ref,
            "bridgeArgv": settings.bridge_argv,
            "pageName": settings.page_name,
            "timeoutMs": settings.timeout_ms,
            "updatedAt": settings.updated_at,
        }))
        .into_response(),
        Err(e) => error_response(e),
    }
}

async fn clear_penpot_settings(State(state): State<Shared>) -> Response {
    match state.exec.workspace().clear_penpot_settings() {
        Ok(()) => ok(json!({"cleared": true})).into_response(),
        Err(e) => error_response(e),
    }
}

async fn detect_penpot(State(_state): State<Shared>, Json(body): Json<Value>) -> Response {
    let candidate = body
        .get("baseUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    match tokio::task::spawn_blocking(move || detect_penpot_service(&candidate)).await {
        Ok(Ok(result)) => ok(result).into_response(),
        Ok(Err(e)) => error_response(e),
        Err(e) => error_response(AppError::Provider(format!("detect task failed: {e}"))),
    }
}

fn build_router(state: Shared, web_dir: &FsPath) -> Router {
    let api = Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/catalog", get(catalog))
        .route("/api/v1/projects", post(create_project))
        .route("/api/v1/projects/{id}/bundle", get(project_bundle))
        .route("/api/v1/projects/{id}/activity", get(project_activity))
        .route("/api/v1/projects/{id}/brief", post(save_brief))
        .route("/api/v1/projects/{id}/brief/analyze", post(analyze_requirement))
        .route("/api/v1/projects/{id}/brief/revise", post(revise_requirement))
        .route("/api/v1/projects/{id}/handoffs", get(list_handoffs))
        .route("/api/v1/library/search", post(library_search))
        .route(
            "/api/v1/library/{entity_type}/{entity_id}",
            get(library_detail),
        )
        .route("/api/v1/competitors/extract", post(extract_competitor))
        .route(
            "/api/v1/settings/extraction",
            get(get_extraction_settings).put(save_extraction_settings),
        )
        .route(
            "/api/v1/penpot/settings",
            get(get_penpot_settings).put(save_penpot_settings).delete(clear_penpot_settings),
        )
        .route("/api/v1/penpot/detect", post(detect_penpot))
        .route("/api/v1/tools/{tool}", post(call_tool))
        .with_state(state);
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE, Method::OPTIONS])
        .allow_headers(Any)
        .expose_headers([axum::http::header::CONTENT_TYPE]);
    let site = ServeDir::new(web_dir).not_found_service(ServeFile::new(web_dir.join("index.html")));
    Router::new().merge(api).fallback_service(site).layer(cors)
}

#[tokio::main]
async fn main() {
    let cfg = load_config();
    if let Err(e) = std::fs::create_dir_all(&cfg.data_dir) {
        eprintln!("cannot create data dir {}: {e}", cfg.data_dir.display());
        std::process::exit(1);
    }
    let db = cfg.data_dir.join("workbench.sqlite3");
    let workspace = match Workspace::open(&db, &cfg.migrations_dir) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("cannot open workspace {}: {e}", db.display());
            std::process::exit(1);
        }
    };
    let exec = match WorkbenchToolExecutor::from_env(workspace) {
        Ok(e) => Arc::new(e),
        Err(e) => {
            eprintln!("invalid server configuration: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = std::fs::create_dir_all(&cfg.asset_dir) {
        eprintln!("cannot create asset dir {}: {e}", cfg.asset_dir.display());
        std::process::exit(1);
    }
    let state = Arc::new(ServerState {
        exec,
        asset_dir: cfg.asset_dir,
        asset_namespace: cfg.asset_namespace,
    });
    let router = build_router(state, &cfg.web_dir);
    let listener = tokio::net::TcpListener::bind(cfg.bind)
        .await
        .unwrap_or_else(|e| {
            eprintln!("cannot bind {}: {e}", cfg.bind);
            std::process::exit(1);
        });
    println!(
        "Design Intelligence Workbench server listening on http://{} (data: {}, web: {})",
        cfg.bind,
        cfg.data_dir.display(),
        cfg.web_dir.display()
    );
    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    if let Err(e) = axum::serve(listener, router)
        .with_graceful_shutdown(shutdown)
        .await
    {
        eprintln!("server error: {e}");
        std::process::exit(1);
    }
}
