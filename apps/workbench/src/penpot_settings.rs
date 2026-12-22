//! Persistent Penpot connection settings. Secrets stay in the helper process; the database
//! stores only non-secret connection descriptors and service URLs.
use crate::mcp_executor::PenpotRuntime;
use crate::phase2::Workspace;
use di_application::AppError;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PenpotConnectionSettings {
    pub configured: bool,
    pub session_id: String,
    pub base_url: String,
    pub file_ref: String,
    pub project_ref: String,
    pub bridge_argv: Vec<String>,
    pub page_name: Option<String>,
    pub timeout_ms: u64,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PenpotConnectionSettingsInput {
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub file_ref: Option<String>,
    #[serde(default)]
    pub project_ref: Option<String>,
    #[serde(default)]
    pub bridge_argv: Option<Vec<String>>,
    #[serde(default)]
    pub page_name: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

impl PenpotConnectionSettings {
    pub fn empty() -> Self {
        Self {
            configured: false,
            session_id: String::new(),
            base_url: String::new(),
            file_ref: String::new(),
            project_ref: String::new(),
            bridge_argv: Vec::new(),
            page_name: None,
            timeout_ms: 30_000,
            updated_at: None,
        }
    }
    pub fn runtime(&self) -> Option<PenpotRuntime> {
        if !self.configured || self.bridge_argv.is_empty() {
            return None;
        }
        Some(PenpotRuntime {
            session_id: self.session_id.clone(),
            base_url: self.base_url.clone(),
            file_ref: self.file_ref.clone(),
            project_ref: self.project_ref.clone(),
            bridge_argv: self.bridge_argv.clone(),
            page_name: self.page_name.clone(),
            timeout_ms: self.timeout_ms.max(1),
        })
    }
}

fn store_err(error: impl std::fmt::Display) -> AppError {
    AppError::Storage(error.to_string())
}

impl Workspace {
    pub fn get_penpot_settings(&self) -> Result<PenpotConnectionSettings, AppError> {
        let conn = self.store().conn();
        let row = conn
            .query_row(
                "SELECT session_id, base_url, file_ref, project_ref, bridge_argv_json,
                        page_name, timeout_ms, updated_at
                 FROM penpot_connection_settings WHERE id = 1",
                [],
                |r| {
                    let argv_json: String = r.get(4)?;
                    let argv: Vec<String> = serde_json::from_str(&argv_json).unwrap_or_default();
                    let timeout_ms: i64 = r.get(6)?;
                    Ok(PenpotConnectionSettings {
                        configured: !argv.is_empty(),
                        session_id: r.get(0)?,
                        base_url: r.get(1)?,
                        file_ref: r.get(2)?,
                        project_ref: r.get(3)?,
                        bridge_argv: argv,
                        page_name: r.get(5)?,
                        timeout_ms: u64::try_from(timeout_ms).unwrap_or(30_000),
                        updated_at: Some(r.get(7)?),
                    })
                },
            )
            .optional()
            .map_err(store_err)?;
        Ok(row.unwrap_or_else(PenpotConnectionSettings::empty))
    }

    pub fn save_penpot_settings(
        &self,
        input: PenpotConnectionSettingsInput,
    ) -> Result<PenpotConnectionSettings, AppError> {
        let current = self.get_penpot_settings()?;
        let session_id = input
            .session_id
            .unwrap_or(current.session_id)
            .trim()
            .chars()
            .take(128)
            .collect::<String>();
        let base_url = input
            .base_url
            .unwrap_or(current.base_url)
            .trim()
            .trim_end_matches('/')
            .chars()
            .take(500)
            .collect::<String>();
        let file_ref = input
            .file_ref
            .unwrap_or(current.file_ref)
            .trim()
            .chars()
            .take(500)
            .collect::<String>();
        let project_ref = input
            .project_ref
            .unwrap_or(current.project_ref)
            .trim()
            .chars()
            .take(500)
            .collect::<String>();
        let bridge_argv = input
            .bridge_argv
            .unwrap_or(current.bridge_argv)
            .into_iter()
            .map(|arg| arg.trim().to_string())
            .filter(|arg| !arg.is_empty())
            .collect::<Vec<_>>();
        if bridge_argv.len() > 32 || bridge_argv.iter().any(|arg| arg.len() > 2048) {
            return Err(AppError::Validation(
                "bridge argv must contain at most 32 entries of 2048 bytes".into(),
            ));
        }
        if base_url.is_empty() {
            return Err(AppError::Validation(
                "baseUrl is required（请填写 Penpot 服务地址，例如 http://localhost:9001）".into(),
            ));
        }
        if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
            return Err(AppError::Validation(
                "baseUrl must start with http:// or https://".into(),
            ));
        }
        let session_id = if session_id.is_empty() { "default".to_string() } else { session_id };
        let file_ref = if file_ref.is_empty() { "current".to_string() } else { file_ref };
        let mut bridge_argv = bridge_argv;
        if bridge_argv.is_empty() {
            bridge_argv = vec![
                "python3".to_string(),
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/penpot/live_bridge.py").to_string(),
            ];
        }
        let timeout_ms = input.timeout_ms.unwrap_or(current.timeout_ms).max(1).min(300_000);
        let page_name = input
            .page_name
            .unwrap_or(current.page_name.unwrap_or_default())
            .trim()
            .chars()
            .take(200)
            .collect::<String>();
        let page_name = if page_name.is_empty() { None } else { Some(page_name) };
        let argv_json =
            serde_json::to_string(&bridge_argv).map_err(|e| AppError::Storage(e.to_string()))?;
        let now = chrono::Utc::now().to_rfc3339();
        self.store()
            .conn()
            .execute(
                "INSERT INTO penpot_connection_settings
                    (id, session_id, base_url, file_ref, project_ref, bridge_argv_json,
                     page_name, timeout_ms, updated_at)
                 VALUES (1,?1,?2,?3,?4,?5,?6,?7,?8)
                 ON CONFLICT(id) DO UPDATE SET
                    session_id=excluded.session_id, base_url=excluded.base_url,
                    file_ref=excluded.file_ref, project_ref=excluded.project_ref,
                    bridge_argv_json=excluded.bridge_argv_json,
                    page_name=excluded.page_name, timeout_ms=excluded.timeout_ms,
                    updated_at=excluded.updated_at",
                params![
                    session_id,
                    base_url,
                    file_ref,
                    project_ref,
                    argv_json,
                    page_name,
                    timeout_ms as i64,
                    now
                ],
            )
            .map_err(store_err)?;
        self.get_penpot_settings()
    }

    pub fn clear_penpot_settings(&self) -> Result<(), AppError> {
        self.store()
            .conn()
            .execute("DELETE FROM penpot_connection_settings WHERE id = 1", [])
            .map_err(store_err)?;
        Ok(())
    }
}

/// Probe a Penpot service base URL. Returns the reachable URL and HTTP status when found.
pub fn detect_penpot_service(candidate: &str) -> Result<serde_json::Value, AppError> {
    let trimmed = candidate.trim().trim_end_matches('/');
    let candidates: Vec<String> = if trimmed.is_empty() {
        vec![
            "http://127.0.0.1:9001".to_string(),
            "http://localhost:9001".to_string(),
            "http://127.0.0.1:3000".to_string(),
        ]
    } else {
        vec![trimmed.to_string()]
    };
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .map_err(|e| AppError::Provider(format!("detect client error: {e}")))?;
    let mut checked: Vec<String> = Vec::new();
    let mut failures: Vec<serde_json::Value> = Vec::new();
    for base in &candidates {
        for path in ["/api/health", "/api/v1/health", "/"] {
            let url = format!("{base}{path}");
            checked.push(url.clone());
            match client.get(&url).send() {
                Ok(resp) if resp.status().is_success() => {
                    let version = resp
                        .headers()
                        .get("server")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    return Ok(serde_json::json!({
                        "found": true,
                        "base_url": base,
                        "probe_url": url,
                        "status": resp.status().as_u16(),
                        "version": version,
                        "checked": checked
                    }));
                }
                Ok(resp) => failures.push(
                    serde_json::json!({"url": url, "status": resp.status().as_u16(), "found": false}),
                ),
                Err(error) => failures.push(
                    serde_json::json!({"url": url, "error": error.to_string(), "found": false}),
                ),
            }
        }
    }
    Ok(serde_json::json!({"found": false, "checked": checked, "failures": failures}))
}
