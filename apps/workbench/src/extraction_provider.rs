//! Extraction provider settings (local command / explicit cloud API) and screenshot analysis.
//! Secrets live in the OS credential store; the database only stores non-secret configuration.
use crate::phase2::Workspace;
use di_application::AppError;
use di_domain::AnalysisCapability;
use di_penpot::session::{CredentialError, CredentialStore, KeychainStore};
use di_vision::{CancelToken, CommandProvider, Provider, ProviderError, ProviderRequest};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::time::Duration;

const CREDENTIAL_SERVICE: &str = "design-intelligence-workbench.extraction";
const CREDENTIAL_ACCOUNT: &str = "cloud-api-key";
const API_KEY_ENV: &str = "DIW_EXTRACTION_API_KEY";
const CLOUD_TIMEOUT: Duration = Duration::from_secs(45);
const LOCAL_TIMEOUT_MS: u64 = 30_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExtractionProviderSettings {
    pub mode: String,
    pub local_command: String,
    pub local_args: Vec<String>,
    pub cloud_endpoint: String,
    pub cloud_model: String,
    pub cloud_prompt_version: String,
    pub agent_instructions: String,
    pub external_enabled: bool,
    pub has_api_key: bool,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExtractionProviderSettingsInput {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub local_command: Option<String>,
    #[serde(default)]
    pub local_args: Option<Vec<String>>,
    #[serde(default)]
    pub cloud_endpoint: Option<String>,
    #[serde(default)]
    pub cloud_model: Option<String>,
    #[serde(default)]
    pub cloud_prompt_version: Option<String>,
    #[serde(default)]
    pub agent_instructions: Option<String>,
    #[serde(default)]
    pub external_enabled: Option<bool>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub clear_api_key: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ScreenshotAnalysis {
    pub screen_type: Option<String>,
    pub description: Option<String>,
    pub extracted_text: Option<String>,
    pub layout_summary: Option<String>,
    pub tags: Vec<String>,
    pub provider: serde_json::Value,
}

fn store_err(error: impl std::fmt::Display) -> AppError {
    AppError::Storage(error.to_string())
}

fn credential_store() -> KeychainStore {
    KeychainStore
}

fn read_api_key() -> Option<String> {
    if let Ok(value) = credential_store().get(CREDENTIAL_SERVICE, CREDENTIAL_ACCOUNT) {
        let trimmed = value.trim().to_string();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    std::env::var(API_KEY_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn validate_settings(
    mode: &str,
    local_command: &str,
    endpoint: &str,
    model: &str,
    external: bool,
) -> Result<(), AppError> {
    match mode {
        "disabled" | "agent_delegated" => Ok(()),
        "local_command" => {
            if local_command.trim().is_empty() {
                return Err(AppError::Validation(
                    "local extraction requires a fixed local command path".into(),
                ));
            }
            if local_command.contains(char::is_whitespace) {
                return Err(AppError::Validation(
                    "local command must be an executable path without inline arguments".into(),
                ));
            }
            Ok(())
        }
        "cloud_api" => {
            if endpoint.trim().is_empty() || !endpoint.trim().starts_with("https://") {
                return Err(AppError::Validation(
                    "cloud endpoint must be an https:// OpenAI-compatible base URL".into(),
                ));
            }
            if model.trim().is_empty() {
                return Err(AppError::Validation("cloud model is required".into()));
            }
            if !external {
                return Err(AppError::Validation(
                    "cloud extraction sends screenshot images externally; confirm external data transfer first".into(),
                ));
            }
            Ok(())
        }
        _ => Err(AppError::Validation(
            "mode must be disabled, local_command, cloud_api or agent_delegated".into(),
        )),
    }
}

impl Workspace {
    pub fn get_extraction_settings(&self) -> Result<ExtractionProviderSettings, AppError> {
        let conn = self.store().conn();
        let row = conn
            .query_row(
                "SELECT mode, local_command, local_args_json, cloud_endpoint, cloud_model,
                        cloud_prompt_version, agent_instructions, external_enabled, updated_at
                 FROM extraction_provider_settings WHERE id = 1",
                [],
                |r| {
                    let args_json: String = r.get(2)?;
                    let args: Vec<String> = serde_json::from_str(&args_json).unwrap_or_default();
                    Ok(ExtractionProviderSettings {
                        mode: r.get(0)?,
                        local_command: r.get(1)?,
                        local_args: args,
                        cloud_endpoint: r.get(3)?,
                        cloud_model: r.get(4)?,
                        cloud_prompt_version: r.get(5)?,
                        agent_instructions: r.get(6)?,
                        external_enabled: r.get::<_, i64>(7)? != 0,
                        has_api_key: false,
                        updated_at: Some(r.get(8)?),
                    })
                },
            )
            .optional()
            .map_err(store_err)?;
        let mut settings = row.unwrap_or(ExtractionProviderSettings {
            mode: "disabled".into(),
            local_command: String::new(),
            local_args: Vec::new(),
            cloud_endpoint: String::new(),
            cloud_model: String::new(),
            cloud_prompt_version: "extract-ui-v1".into(),
            agent_instructions: String::new(),
            external_enabled: false,
            has_api_key: false,
            updated_at: None,
        });
        settings.has_api_key = read_api_key().is_some();
        Ok(settings)
    }

    pub fn save_extraction_settings(
        &self,
        input: ExtractionProviderSettingsInput,
    ) -> Result<ExtractionProviderSettings, AppError> {
        let current = self.get_extraction_settings()?;
        let mode = input
            .mode
            .unwrap_or_else(|| current.mode.clone())
            .trim()
            .to_string();
        let local_command = input
            .local_command
            .unwrap_or_else(|| current.local_command.clone())
            .trim()
            .to_string();
        let local_args = input
            .local_args
            .unwrap_or_else(|| current.local_args.clone());
        if local_args.len() > 32 || local_args.iter().any(|arg| arg.len() > 2048) {
            return Err(AppError::Validation(
                "local args must contain at most 32 entries of 2048 bytes".into(),
            ));
        }
        let cloud_endpoint = input
            .cloud_endpoint
            .unwrap_or_else(|| current.cloud_endpoint.clone())
            .trim()
            .to_string();
        let cloud_model = input
            .cloud_model
            .unwrap_or_else(|| current.cloud_model.clone())
            .trim()
            .to_string();
        let cloud_prompt_version = input
            .cloud_prompt_version
            .unwrap_or_else(|| current.cloud_prompt_version.clone())
            .trim()
            .to_string();
        let cloud_prompt_version: String = if cloud_prompt_version.is_empty() {
            "extract-ui-v1".into()
        } else {
            cloud_prompt_version.chars().take(80).collect()
        };
        let agent_instructions = input
            .agent_instructions
            .unwrap_or_else(|| current.agent_instructions.clone())
            .trim()
            .chars()
            .take(4000)
            .collect::<String>();
        let external_enabled = input.external_enabled.unwrap_or(current.external_enabled);
        validate_settings(
            &mode,
            &local_command,
            &cloud_endpoint,
            &cloud_model,
            external_enabled,
        )?;

        if input.clear_api_key {
            match credential_store().delete(CREDENTIAL_SERVICE, CREDENTIAL_ACCOUNT) {
                Ok(()) | Err(CredentialError::Missing(_)) => {}
                Err(error) => return Err(AppError::Storage(error.to_string())),
            }
        }
        if let Some(api_key) = input.api_key {
            let trimmed = api_key.trim();
            if !trimmed.is_empty() {
                credential_store()
                    .put(CREDENTIAL_SERVICE, CREDENTIAL_ACCOUNT, trimmed)
                    .map_err(|e| AppError::Storage(format!("credential store failed: {e}")))?;
            }
        }

        let args_json =
            serde_json::to_string(&local_args).map_err(|e| AppError::Storage(e.to_string()))?;
        let now = chrono::Utc::now().to_rfc3339();
        self.store()
            .conn()
            .execute(
                "INSERT INTO extraction_provider_settings
                    (id, mode, local_command, local_args_json, cloud_endpoint, cloud_model,
                     cloud_prompt_version, agent_instructions, external_enabled, updated_at)
                 VALUES (1,?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(id) DO UPDATE SET
                    mode=excluded.mode, local_command=excluded.local_command,
                    local_args_json=excluded.local_args_json,
                    cloud_endpoint=excluded.cloud_endpoint, cloud_model=excluded.cloud_model,
                    cloud_prompt_version=excluded.cloud_prompt_version,
                    agent_instructions=excluded.agent_instructions,
                    external_enabled=excluded.external_enabled, updated_at=excluded.updated_at",
                params![
                    mode,
                    local_command,
                    args_json,
                    cloud_endpoint,
                    cloud_model,
                    cloud_prompt_version,
                    agent_instructions,
                    if external_enabled { 1 } else { 0 },
                    now
                ],
            )
            .map_err(store_err)?;
        self.get_extraction_settings()
    }
}

fn provider_error(error: ProviderError) -> AppError {
    AppError::Provider(error.to_string())
}

fn extract_payload_fields(payload: &serde_json::Value) -> Result<ScreenshotAnalysis, AppError> {
    let object = payload
        .as_object()
        .ok_or_else(|| AppError::Provider("provider payload must be a JSON object".into()))?;
    let text_field = |key: &str| -> Option<String> {
        object
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| v.chars().take(4000).collect())
    };
    let tags = object
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(|v| v.chars().take(48).collect())
                .take(24)
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    Ok(ScreenshotAnalysis {
        screen_type: text_field("screen_type"),
        description: text_field("description"),
        extracted_text: text_field("extracted_text"),
        layout_summary: text_field("layout_summary"),
        tags,
        provider: serde_json::Value::Null,
    })
}

fn cloud_prompt(prompt_version: &str) -> String {
    format!(
        "You extract structured product-design knowledge from a competitor app screenshot. \
         Return ONLY a JSON object with keys: screen_type (short string), description (string), \
         extracted_text (all visible UI text, preserving line breaks), layout_summary (concise string), \
         tags (array of short strings). Do not invent text that is not visible. prompt_version={prompt_version}"
    )
}

fn call_cloud_provider(
    settings: &ExtractionProviderSettings,
    data_url: &str,
    filename: &str,
    width: u32,
    height: u32,
) -> Result<ScreenshotAnalysis, AppError> {
    if !settings.external_enabled {
        return Err(AppError::PolicyBlocked(
            "cloud extraction is disabled until external data transfer is confirmed".into(),
        ));
    }
    let api_key = read_api_key().ok_or_else(|| {
        AppError::Provider("cloud API key is not configured in the OS credential store".into())
    })?;
    let endpoint = settings.cloud_endpoint.trim().trim_end_matches('/');
    let url = if endpoint.ends_with("/chat/completions") {
        endpoint.to_string()
    } else {
        format!("{endpoint}/chat/completions")
    };
    let body = serde_json::json!({
        "model": settings.cloud_model,
        "temperature": 0,
        "messages": [
            {"role": "system", "content": "You are a precise UI screenshot extraction assistant. Respond with JSON only."},
            {"role": "user", "content": [
                {"type": "text", "text": format!("{} filename={} size={}x{}", cloud_prompt(&settings.cloud_prompt_version), filename, width, height)},
                {"type": "image_url", "image_url": {"url": data_url}}
            ]}
        ]
    });
    let client = reqwest::blocking::Client::builder()
        .timeout(CLOUD_TIMEOUT)
        .build()
        .map_err(|e| AppError::Provider(format!("cloud client error: {e}")))?;
    let response = client
        .post(&url)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .map_err(|e| AppError::Provider(format!("cloud extraction request failed: {e}")))?;
    let status = response.status();
    let response_text = response
        .text()
        .map_err(|e| AppError::Provider(format!("cloud response read failed: {e}")))?;
    if !status.is_success() {
        return Err(AppError::Provider(format!(
            "cloud extraction returned HTTP {}",
            status.as_u16()
        )));
    }
    let envelope: serde_json::Value = serde_json::from_str(&response_text)
        .map_err(|e| AppError::Provider(format!("cloud response was not JSON: {e}")))?;
    let content = envelope
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            AppError::Provider("cloud response missing choices[0].message.content".into())
        })?;
    let cleaned = content
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let payload: serde_json::Value = serde_json::from_str(cleaned)
        .map_err(|e| AppError::Provider(format!("cloud model did not return valid JSON: {e}")))?;
    let mut analysis = extract_payload_fields(&payload)?;
    let model = envelope
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or(&settings.cloud_model)
        .to_string();
    analysis.provider = serde_json::json!({
        "mode": "cloud_api",
        "model": model,
        "prompt_version": settings.cloud_prompt_version,
        "confidence": 0.75,
    });
    Ok(analysis)
}

fn analyze_screenshot(
    settings: &ExtractionProviderSettings,
    data_url: &str,
    filename: &str,
    width: u32,
    height: u32,
    project_id: &str,
    rights_basis: &str,
) -> Result<Option<ScreenshotAnalysis>, AppError> {
    match settings.mode.as_str() {
        "disabled" | "agent_delegated" => Ok(None),
        "local_command" => {
            validate_settings(
                &settings.mode,
                &settings.local_command,
                &settings.cloud_endpoint,
                &settings.cloud_model,
                settings.external_enabled,
            )?;
            let provider = CommandProvider::new(
                "local-command",
                AnalysisCapability::Ocr,
                settings.local_command.clone(),
                settings.local_args.clone(),
                LOCAL_TIMEOUT_MS,
            );
            let request = ProviderRequest {
                task_id: format!("competitor-extract-{filename}"),
                capability: AnalysisCapability::Ocr,
                input_ref: filename.to_string(),
                source_ref: "competitor_screenshot".to_string(),
                asset_id: None,
                project_id: project_id.to_string(),
                metadata: serde_json::json!({
                    "filename": filename,
                    "width": width,
                    "height": height,
                    "data_url": data_url,
                    "rights_basis": rights_basis,
                }),
            };
            let cancel = CancelToken::new();
            let output = provider
                .analyze(&request, &cancel)
                .map_err(provider_error)?;
            output.validate().map_err(provider_error)?;
            let mut analysis = extract_payload_fields(&output.payload)?;
            analysis.provider = serde_json::json!({
                "mode": "local_command",
                "model": output.model,
                "confidence": output.confidence,
                "regions": output.regions.len(),
            });
            Ok(Some(analysis))
        }
        "cloud_api" => call_cloud_provider(settings, data_url, filename, width, height).map(Some),
        other => Err(AppError::Validation(format!(
            "unsupported extraction mode: {other}"
        ))),
    }
}

/// Pre-flight analysis before any database write; returns one entry per screenshot.
pub(crate) fn analyze_competitor_screenshots(
    settings: &ExtractionProviderSettings,
    screenshots: &[crate::competitor::CompetitorScreenshotInput],
    project_id: &str,
    rights_basis: &str,
) -> Result<Vec<Option<ScreenshotAnalysis>>, AppError> {
    if matches!(settings.mode.as_str(), "disabled" | "agent_delegated") {
        return Ok(vec![None; screenshots.len()]);
    }
    let mut results = Vec::with_capacity(screenshots.len());
    for shot in screenshots {
        let filename = crate::competitor::safe_image_filename_public(&shot.filename)?;
        let bytes = crate::competitor::decode_base64_public(&shot.data_url)?;
        let (width, height, _mime) = crate::competitor::image_dimensions_public(&bytes)?;
        results.push(analyze_screenshot(
            settings,
            &shot.data_url,
            &filename,
            width,
            height,
            project_id,
            rights_basis,
        )?);
    }
    Ok(results)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RequirementAnalysis {
    pub facts: Vec<String>,
    pub assumptions: Vec<String>,
    pub unknowns: Vec<String>,
    pub model: String,
    pub prompt_version: String,
}

fn string_list(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(|v| v.chars().take(2000).collect::<String>())
                .take(32)
                .collect()
        })
        .unwrap_or_default()
}

impl Workspace {
    /// Analyze a raw requirement statement with the configured OpenAI-compatible text model.
    /// The result is structured into facts/assumptions/unknowns and is never saved implicitly.
    pub fn analyze_requirement_text(&self, input: &str) -> Result<RequirementAnalysis, AppError> {
        let text = input.trim();
        if text.is_empty() {
            return Err(AppError::Validation("requirement input is required".into()));
        }
        if text.chars().count() > 8000 {
            return Err(AppError::Validation(
                "requirement input must be at most 8000 characters".into(),
            ));
        }
        let settings = self.get_extraction_settings()?;
        if settings.mode != "cloud_api" {
            return Err(AppError::Validation(
                "需求梳理需要云端 AI 模型：请先在“设置 → 模型与提取”配置 OpenAI 兼容端点与 API Key".into(),
            ));
        }
        validate_settings(
            &settings.mode,
            &settings.local_command,
            &settings.cloud_endpoint,
            &settings.cloud_model,
            settings.external_enabled,
        )?;
        let api_key = read_api_key().ok_or_else(|| {
            AppError::Provider("cloud API key is not configured in the OS credential store".into())
        })?;
        let endpoint = settings.cloud_endpoint.trim().trim_end_matches('/');
        let url = if endpoint.ends_with("/chat/completions") {
            endpoint.to_string()
        } else {
            format!("{endpoint}/chat/completions")
        };
        let prompt = format!(
            "You are a senior product designer. Turn the user's raw requirement into a precise \
             design brief for UI/prototype work. Return ONLY a JSON object with keys: \
             facts (confirmed requirements and constraints), assumptions (reasonable design \
             assumptions that still need confirmation), unknowns (open questions). Each value \
             must be an array of concise Chinese strings. Do not invent hard requirements that \
             are not implied by the input. Input:\n{text}"
        );
        let body = serde_json::json!({
            "model": settings.cloud_model,
            "temperature": 0.2,
            "messages": [
                {"role": "system", "content": "You analyze product requirements and respond with JSON only."},
                {"role": "user", "content": prompt}
            ]
        });
        let client = reqwest::blocking::Client::builder()
            .timeout(CLOUD_TIMEOUT)
            .build()
            .map_err(|e| AppError::Provider(format!("cloud client error: {e}")))?;
        let response = client
            .post(&url)
            .bearer_auth(api_key)
            .json(&body)
            .send()
            .map_err(|e| AppError::Provider(format!("requirement analysis request failed: {e}")))?;
        let status = response.status();
        let body_text = response
            .text()
            .map_err(|e| AppError::Provider(format!("requirement analysis response failed: {e}")))?;
        if !status.is_success() {
            return Err(AppError::Provider(format!(
                "requirement analysis returned HTTP {}",
                status.as_u16()
            )));
        }
        let envelope: serde_json::Value = serde_json::from_str(&body_text)
            .map_err(|e| AppError::Provider(format!("requirement response was not JSON: {e}")))?;
        let content = envelope
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::Provider("cloud response missing choices[0].message.content".into()))?;
        let cleaned = content
            .trim()
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim();
        let payload: serde_json::Value = serde_json::from_str(cleaned)
            .map_err(|e| AppError::Provider(format!("model did not return valid JSON: {e}")))?;
        let object = payload
            .as_object()
            .ok_or_else(|| AppError::Provider("requirement analysis must be a JSON object".into()))?;
        let facts = string_list(object.get("facts"));
        let assumptions = string_list(object.get("assumptions"));
        let unknowns = string_list(object.get("unknowns"));
        if facts.is_empty() && assumptions.is_empty() && unknowns.is_empty() {
            return Err(AppError::Provider(
                "model returned no facts, assumptions or unknowns".into(),
            ));
        }
        let model = envelope
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or(&settings.cloud_model)
            .to_string();
        Ok(RequirementAnalysis {
            facts,
            assumptions,
            unknowns,
            model,
            prompt_version: settings.cloud_prompt_version,
        })
    }
}
