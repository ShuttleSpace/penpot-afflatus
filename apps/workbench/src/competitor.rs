//! Competitor app screenshot extraction: decode/validate screenshots, persist assets and
//! normalized app/screen references, and project them into the searchable library.
use crate::phase2::Workspace;
use chrono::{DateTime, Utc};
use di_application::phase2::KnowledgeService;
use di_application::{AppError, SystemClock};
use di_asset_store::{sha256_hex, AssetStore, StoreConfig};
use di_domain::{
    AssetId, EntityKind, OperationFlags, OriginKind, PolicySnapshotId, PolicyStatus, ProjectId,
    Sha256Digest, SourceId, SourcePolicy,
};
use di_retrieval::{upsert_document, LibraryRecord};
use rusqlite::params;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_SCREENSHOTS: usize = 24;
const MAX_IMAGE_BYTES: usize = 12 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompetitorAppInput {
    pub name: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub source_url: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CompetitorVisualInput {
    #[serde(default)]
    pub palette: Vec<String>,
    #[serde(default)]
    pub avg_luminance: Option<f64>,
    #[serde(default)]
    pub contrast: Option<f64>,
    #[serde(default)]
    pub orientation: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompetitorScreenshotInput {
    pub filename: String,
    pub data_url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub screen_type: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub extracted_text: String,
    #[serde(default)]
    pub layout_summary: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub visual: Option<CompetitorVisualInput>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompetitorExtractionRequest {
    pub project_id: String,
    pub app: CompetitorAppInput,
    pub rights_basis: String,
    pub rights_declaration: String,
    pub screenshots: Vec<CompetitorScreenshotInput>,
}

fn parse_origin(value: &str) -> Result<OriginKind, AppError> {
    let origin = OriginKind::parse(value)
        .map_err(|_| AppError::Validation(format!("unsupported rights_basis: {value}")))?;
    if matches!(origin, OriginKind::Unknown | OriginKind::TransientExternal) {
        return Err(AppError::Validation(
            "persistent library extraction requires user_owned, open_licensed or authorized_external rights".into(),
        ));
    }
    Ok(origin)
}

fn decode_base64(input: &str) -> Result<Vec<u8>, AppError> {
    let payload = if let Some((header, rest)) = input.split_once(',') {
        if !header.starts_with("data:") || !header.ends_with(";base64") {
            return Err(AppError::Validation(
                "screenshot data URL must be base64 encoded".into(),
            ));
        }
        rest
    } else {
        input
    };
    let clean: Vec<u8> = payload
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Err(AppError::Validation("screenshot file is empty".into()));
    }
    if clean.len() % 4 != 0 {
        return Err(AppError::Validation(
            "invalid base64 length in screenshot".into(),
        ));
    }
    let value = |byte: u8| -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let mut values = Vec::with_capacity(clean.len() * 3 / 4);
    let chunk_count = clean.len() / 4;
    for (index, chunk) in clean.chunks(4).enumerate() {
        let last = index + 1 == chunk_count;
        let a = value(chunk[0])
            .ok_or_else(|| AppError::Validation("invalid base64 character in screenshot".into()))?;
        let b = value(chunk[1])
            .ok_or_else(|| AppError::Validation("invalid base64 character in screenshot".into()))?;
        let c_pad = chunk[2] == b'=';
        let d_pad = chunk[3] == b'=';
        if (c_pad || d_pad) && !last {
            return Err(AppError::Validation(
                "invalid base64 padding in screenshot".into(),
            ));
        }
        if c_pad && !d_pad {
            return Err(AppError::Validation(
                "invalid base64 padding in screenshot".into(),
            ));
        }
        let c = if c_pad {
            0
        } else {
            value(chunk[2]).ok_or_else(|| {
                AppError::Validation("invalid base64 character in screenshot".into())
            })?
        };
        let d = if d_pad {
            0
        } else {
            value(chunk[3]).ok_or_else(|| {
                AppError::Validation("invalid base64 character in screenshot".into())
            })?
        };
        values.push((a << 2) | (b >> 4));
        if !c_pad {
            values.push((b << 4) | (c >> 2));
        }
        if !d_pad {
            values.push((c << 6) | d);
        }
    }
    if values.len() > MAX_IMAGE_BYTES {
        return Err(AppError::Validation(format!(
            "screenshot exceeds {} MB limit",
            MAX_IMAGE_BYTES / 1024 / 1024
        )));
    }
    Ok(values)
}

fn image_dimensions(bytes: &[u8]) -> Result<(u32, u32, &'static str), AppError> {
    if bytes.len() >= 24 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        if w == 0 || h == 0 {
            return Err(AppError::Validation("invalid PNG dimensions".into()));
        }
        return Ok((w, h, "image/png"));
    }
    if bytes.len() >= 10 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
        if w == 0 || h == 0 {
            return Err(AppError::Validation("invalid GIF dimensions".into()));
        }
        return Ok((w, h, "image/gif"));
    }
    if bytes.len() >= 4 && bytes[0] == 0xff && bytes[1] == 0xd8 {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xff {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
                i += 2;
                continue;
            }
            if marker == 0xd9 || marker == 0xda {
                break;
            }
            let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            if len < 2 || i + 2 + len > bytes.len() {
                break;
            }
            if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                if w == 0 || h == 0 {
                    return Err(AppError::Validation("invalid JPEG dimensions".into()));
                }
                return Ok((w, h, "image/jpeg"));
            }
            i += 2 + len;
        }
        return Err(AppError::Validation("JPEG dimensions not found".into()));
    }
    Err(AppError::Validation(
        "unsupported screenshot format; use PNG, JPEG or GIF".into(),
    ))
}

pub(crate) fn safe_image_filename_public(name: &str) -> Result<String, AppError> {
    safe_image_filename(name)
}

pub(crate) fn decode_base64_public(input: &str) -> Result<Vec<u8>, AppError> {
    decode_base64(input)
}

pub(crate) fn image_dimensions_public(bytes: &[u8]) -> Result<(u32, u32, &'static str), AppError> {
    image_dimensions(bytes)
}

fn safe_image_filename(name: &str) -> Result<String, AppError> {
    let base = Path::new(name)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .trim();
    if base.is_empty() || base.len() > 120 {
        return Err(AppError::Validation(
            "screenshot filename is invalid".into(),
        ));
    }
    let ext = Path::new(base)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let normalized_ext = match ext.as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpg",
        "gif" => "gif",
        _ => {
            return Err(AppError::Validation(format!(
                "screenshot {base} must be PNG, JPEG or GIF"
            )));
        }
    };
    let stem: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let stem = stem.trim();
    let stem = if stem.is_empty() { "screenshot" } else { stem };
    Ok(format!("{stem}.{normalized_ext}"))
}

fn new_id(prefix: &str, now: DateTime<Utc>, index: usize) -> String {
    format!(
        "{prefix}-{}-{}-{index}",
        now.timestamp_millis(),
        now.timestamp_subsec_nanos()
    )
}

fn normalized_tags(input: &[String], extra: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in input
        .iter()
        .map(String::as_str)
        .chain(extra.iter().copied())
    {
        let trimmed = value.trim();
        if !trimmed.is_empty() && !out.iter().any(|v| v == trimmed) {
            out.push(trimmed.chars().take(48).collect());
        }
    }
    out
}

fn sanitize_palette(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| v.starts_with('#') && (4..=9).contains(&v.len()))
        .take(12)
        .collect()
}

fn provider_sources(
    settings: &crate::extraction_provider::ExtractionProviderSettings,
) -> Vec<&'static str> {
    let mut sources = vec!["user_uploaded_screenshot", "local_visual_metadata"];
    match settings.mode.as_str() {
        "local_command" => sources.push("local_extraction_provider"),
        "cloud_api" => sources.push("cloud_extraction_provider"),
        "agent_delegated" => sources.push("agent_delegated_extraction"),
        _ => {}
    }
    sources
}

impl Workspace {
    /// Extract a competitor app + screenshots into structured assets, evidence, reference records
    /// and searchable library documents. Requires explicit authorized/owned rights declaration.
    pub fn extract_competitor_screenshots(
        &self,
        request: CompetitorExtractionRequest,
        asset_root: &Path,
        asset_namespace: &str,
    ) -> Result<serde_json::Value, AppError> {
        let project_id = ProjectId::parse(request.project_id.trim())?;
        if self.get_project(&project_id)?.id != project_id {
            return Err(AppError::NotFound(format!(
                "project {}",
                project_id.as_str()
            )));
        }
        let app_name = request.app.name.trim();
        if app_name.is_empty() {
            return Err(AppError::Validation(
                "competitor app name is required".into(),
            ));
        }
        let declaration = request.rights_declaration.trim();
        if declaration.is_empty() {
            return Err(AppError::Validation(
                "rights_declaration must describe the basis for using these screenshots".into(),
            ));
        }
        let origin = parse_origin(request.rights_basis.trim())?;
        if request.screenshots.is_empty() {
            return Err(AppError::Validation(
                "at least one screenshot is required".into(),
            ));
        }
        if request.screenshots.len() > MAX_SCREENSHOTS {
            return Err(AppError::Validation(format!(
                "at most {MAX_SCREENSHOTS} screenshots per extraction"
            )));
        }
        let provider_settings = self.get_extraction_settings()?;
        let analyses = crate::extraction_provider::analyze_competitor_screenshots(
            &provider_settings,
            &request.screenshots,
            project_id.as_str(),
            origin.as_str(),
        )?;
        let asset_store = AssetStore::open(asset_root, StoreConfig::new(asset_namespace))
            .map_err(|e| AppError::Storage(e.to_string()))?;
        let now = Utc::now();
        let source_id = SourceId::parse(new_id("src-comp", now, 0))?;
        let policy_id = PolicySnapshotId::parse(new_id("pol-comp", now, 0))?;
        let permissions = OperationFlags {
            can_display: true,
            can_analyze_transiently: true,
            can_store_metadata: true,
            can_persist_binary: true,
            can_cache: true,
            can_index_text: true,
            can_store_derived_summary: true,
            can_embed: true,
            can_export: true,
            requires_attribution: matches!(
                origin,
                OriginKind::OpenLicensed | OriginKind::AuthorizedExternal
            ),
            retention_ttl_seconds: 0,
        };
        let policy = SourcePolicy {
            id: policy_id.clone(),
            source_id: source_id.clone(),
            version: "v1".into(),
            origin,
            status: PolicyStatus::Active,
            permissions,
            expires_at: None,
            revoked_at: None,
        };
        self.store()
            .insert_source(
                &source_id,
                app_name,
                "competitor_screenshot",
                "reference",
                now,
            )
            .map_err(|e| AppError::Storage(e.to_string()))?;
        self.store()
            .insert_policy(&policy)
            .map_err(|e| AppError::Storage(e.to_string()))?;

        let platforms: Vec<String> = request
            .app
            .platforms
            .iter()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        let app_id = new_id("app-comp", now, 0);
        let default_platform = platforms
            .first()
            .cloned()
            .unwrap_or_else(|| "unknown".into());
        let app_observation = serde_json::json!({
            "app_id": app_id,
            "name": app_name,
            "publisher": request.app.publisher.trim(),
            "category": request.app.category.trim(),
            "platforms": platforms,
            "source_url": request.app.source_url.trim(),
            "rights_basis": origin.as_str(),
            "rights_declaration": declaration,
            "project_id": project_id.as_str(),
            "extraction_sources": provider_sources(&provider_settings),
            "extraction_provider": {"mode": provider_settings.mode, "model": provider_settings.cloud_model},
        });

        struct PendingScreen {
            screen_id: String,
            entity_kind: EntityKind,
            title: String,
            tags: Vec<String>,
            body: String,
            observation: serde_json::Value,
            evidence_id: String,
        }
        let mut pending_screens: Vec<PendingScreen> = Vec::new();
        let mut screenshot_results: Vec<serde_json::Value> = Vec::new();

        {
            use rusqlite::OptionalExtension;
            let mut conn = self.store().conn();
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Storage(e.to_string()))?;
            tx.execute(
                "INSERT INTO apps(id, name, publisher, category, platforms_json, source_id, source_url, metadata_json, created_at, updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
                params![
                    app_id,
                    app_name,
                    if request.app.publisher.trim().is_empty() { None } else { Some(request.app.publisher.trim()) },
                    if request.app.category.trim().is_empty() { None } else { Some(request.app.category.trim()) },
                    serde_json::to_string(&platforms).map_err(|e| AppError::Storage(e.to_string()))?,
                    source_id.as_str(),
                    if request.app.source_url.trim().is_empty() { None } else { Some(request.app.source_url.trim()) },
                    app_observation.to_string(),
                    now.to_rfc3339(),
                ],
            )
            .map_err(|e| AppError::Storage(e.to_string()))?;

            for (index, shot) in request.screenshots.iter().enumerate() {
                let analysis = analyses[index].as_ref();
                let filename = safe_image_filename(&shot.filename)?;
                let bytes = decode_base64(&shot.data_url)?;
                let (width, height, mime) = image_dimensions(&bytes)?;
                if let Some(expected_ext) =
                    Path::new(&filename).extension().and_then(|e| e.to_str())
                {
                    let expected_mime = match expected_ext {
                        "png" => "image/png",
                        "jpg" => "image/jpeg",
                        "gif" => "image/gif",
                        _ => "",
                    };
                    if expected_mime != mime {
                        return Err(AppError::Validation(format!(
                            "screenshot {filename} extension does not match its image content"
                        )));
                    }
                }
                let digest_hex = sha256_hex(&bytes);
                let digest = Sha256Digest::parse(digest_hex.clone())?;
                let stored = asset_store
                    .put(asset_namespace, &filename, &bytes)
                    .map_err(|e| {
                        AppError::Validation(format!("asset store rejected {filename}: {e}"))
                    })?;
                let existing_asset: Option<String> = tx
                    .query_row(
                        "SELECT id FROM assets WHERE sha256 = ?1",
                        params![digest.as_str()],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|e| AppError::Storage(e.to_string()))?;
                let asset_id = if let Some(existing) = existing_asset {
                    existing
                } else {
                    let asset_id = new_id("ast-comp", now, index);
                    let visual = shot.visual.clone().unwrap_or_default();
                    let palette = sanitize_palette(&visual.palette);
                    let metadata = serde_json::json!({
                        "original_filename": filename,
                        "width": width,
                        "height": height,
                        "palette": palette,
                        "avg_luminance": visual.avg_luminance,
                        "contrast": visual.contrast,
                        "orientation": visual.orientation,
                        "rights_basis": origin.as_str(),
                    });
                    tx.execute(
                        "INSERT INTO assets(id, sha256, relative_path, mime_type, size_bytes, width, height, rights_declaration, policy_status, source_id, source_url, metadata_json, created_at, origin_kind, rights_state, policy_snapshot_id, retention_until, policy_invalidated_at)
                         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'approved',?9,?10,?11,?12,?13,'approved',?14,NULL,NULL)",
                        params![
                            asset_id,
                            digest.as_str(),
                            format!("{asset_namespace}/{}", stored.filename),
                            stored.mime,
                            bytes.len() as i64,
                            width as i64,
                            height as i64,
                            declaration,
                            source_id.as_str(),
                            if request.app.source_url.trim().is_empty() { None } else { Some(request.app.source_url.trim()) },
                            metadata.to_string(),
                            now.to_rfc3339(),
                            origin.as_str(),
                            policy_id.as_str(),
                        ],
                    )
                    .map_err(|e| AppError::Storage(e.to_string()))?;
                    let asset_id = AssetId::parse(asset_id)?;
                    let _ = asset_id;
                    asset_id.to_string()
                };

                let screen_id = new_id("scr-comp", now, index);
                let title = if shot.title.trim().is_empty() {
                    Path::new(&filename)
                        .file_stem()
                        .and_then(|v| v.to_str())
                        .unwrap_or("未命名界面")
                        .to_string()
                } else {
                    shot.title.trim().to_string()
                };
                let screen_type = if !shot.screen_type.trim().is_empty() {
                    shot.screen_type.trim().to_string()
                } else if let Some(value) = analysis.and_then(|a| a.screen_type.clone()) {
                    value
                } else {
                    "screen".to_string()
                };
                let visual = shot.visual.clone().unwrap_or_default();
                let palette = sanitize_palette(&visual.palette);
                let orientation = visual.orientation.clone().unwrap_or_else(|| {
                    if width >= height {
                        "landscape".into()
                    } else {
                        "portrait".into()
                    }
                });
                let auto_layout = format!(
                    "{} 界面，{}×{}，主色调 {}",
                    if orientation == "landscape" {
                        "横向"
                    } else {
                        "纵向"
                    },
                    width,
                    height,
                    if palette.is_empty() {
                        "待分析".into()
                    } else {
                        palette.join(" / ")
                    }
                );
                let layout_summary = if !shot.layout_summary.trim().is_empty() {
                    shot.layout_summary.trim().to_string()
                } else if let Some(value) = analysis.and_then(|a| a.layout_summary.clone()) {
                    value
                } else {
                    auto_layout
                };
                let description_value = if !shot.description.trim().is_empty() {
                    shot.description.trim().to_string()
                } else {
                    analysis
                        .and_then(|a| a.description.clone())
                        .unwrap_or_default()
                };
                let extracted_text_value = if !shot.extracted_text.trim().is_empty() {
                    shot.extracted_text.trim().to_string()
                } else {
                    analysis
                        .and_then(|a| a.extracted_text.clone())
                        .unwrap_or_default()
                };
                let mut tag_inputs = shot.tags.clone();
                if let Some(a) = analysis {
                    tag_inputs.extend(a.tags.iter().cloned());
                }
                let tags = normalized_tags(
                    &tag_inputs,
                    &[
                        app_name,
                        &screen_type,
                        &default_platform,
                        request.app.category.trim(),
                    ],
                );
                tx.execute(
                    "INSERT INTO screens(id, app_id, name, platform, screen_type, state, description, layout_summary, sections_json, design_tokens_json, evidence_status, confidence, created_at, updated_at)
                     VALUES (?1,?2,?3,?4,?5,NULL,?6,?7,'[]',?8,'unverified',0.8,?9,?9)",
                    params![
                        screen_id,
                        app_id,
                        title,
                        default_platform,
                        screen_type,
                        if description_value.is_empty() { None } else { Some(description_value.as_str()) },
                        layout_summary,
                        serde_json::json!({
                            "palette": palette,
                            "avg_luminance": visual.avg_luminance,
                            "contrast": visual.contrast,
                            "orientation": orientation,
                            "width": width,
                            "height": height,
                            "extraction_provider": analysis.map(|a| a.provider.clone()),
                        })
                        .to_string(),
                        now.to_rfc3339(),
                    ],
                )
                .map_err(|e| AppError::Storage(e.to_string()))?;
                tx.execute(
                    "INSERT INTO screen_assets(screen_id, asset_id, role, sort_order) VALUES (?1,?2,'reference',?3)",
                    params![screen_id, asset_id, index as i64],
                )
                .map_err(|e| AppError::Storage(e.to_string()))?;
                let evidence_id = new_id("ev-comp", now, index);
                let claim = format!("竞品 {} 的界面截图「{}」", app_name, title);
                tx.execute(
                    "INSERT INTO evidence(id, claim, source_type, source_ref, source_url, captured_at, verification_status, confidence, policy_snapshot_id, locator_json, notes, created_at)
                     VALUES (?1,?2,'asset',?3,?4,?5,'unverified',0.8,?6,?7,?8,?5)",
                    params![
                        evidence_id,
                        claim,
                        asset_id,
                        if request.app.source_url.trim().is_empty() { None } else { Some(request.app.source_url.trim()) },
                        now.to_rfc3339(),
                        policy_id.as_str(),
                        serde_json::json!({
                            "asset_id": asset_id,
                            "sha256": digest_hex,
                            "width": width,
                            "height": height,
                            "screen_id": screen_id,
                            "palette": palette,
                            "extraction_provider": analysis.map(|a| a.provider.clone()),
                        })
                        .to_string(),
                        if extracted_text_value.is_empty() { None } else { Some(extracted_text_value.as_str()) },
                    ],
                )
                .map_err(|e| AppError::Storage(e.to_string()))?;

                let extracted_text = extracted_text_value.as_str();
                let description = description_value.as_str();
                let mut body_parts = vec![
                    format!("竞品：{app_name}"),
                    format!("界面：{title}"),
                    format!("平台：{default_platform}"),
                    format!("类型：{screen_type}"),
                    format!("布局：{layout_summary}"),
                    format!("尺寸：{width}×{height}"),
                ];
                if !palette.is_empty() {
                    body_parts.push(format!("主色：{}", palette.join(" ")));
                }
                if !description.is_empty() {
                    body_parts.push(format!("说明：{description}"));
                }
                if !extracted_text.is_empty() {
                    body_parts.push(format!("界面文字：{extracted_text}"));
                }
                if !tags.is_empty() {
                    body_parts.push(format!("标签：{}", tags.join(" ")));
                }
                let body = body_parts.join("\n");
                let observation = serde_json::json!({
                    "extraction_kind": "competitor_screenshot",
                    "app_id": app_id,
                    "app_name": app_name,
                    "publisher": request.app.publisher.trim(),
                    "category": request.app.category.trim(),
                    "platform": default_platform,
                    "platforms": platforms,
                    "screen_type": screen_type,
                    "title": title,
                    "description": description,
                    "extracted_text": extracted_text,
                    "layout_summary": layout_summary,
                    "tags": tags,
                    "dimensions": {"width": width, "height": height},
                    "orientation": orientation,
                    "palette": palette,
                    "avg_luminance": visual.avg_luminance,
                    "contrast": visual.contrast,
                    "asset_id": asset_id,
                    "sha256": digest_hex,
                    "source_url": request.app.source_url.trim(),
                    "rights_basis": origin.as_str(),
                    "rights_declaration": declaration,
                    "project_id": project_id.as_str(),
                    "extraction_provider": analysis.map(|a| a.provider.clone()),
                    "machine_only": true,
                });
                pending_screens.push(PendingScreen {
                    screen_id: screen_id.clone(),
                    entity_kind: EntityKind::Screen,
                    title: title.clone(),
                    tags: tags.clone(),
                    body: body.clone(),
                    observation: observation.clone(),
                    evidence_id,
                });
                screenshot_results.push(serde_json::json!({
                    "screen_id": screen_id,
                    "app_id": app_id,
                    "asset_id": asset_id,
                    "title": title,
                    "filename": filename,
                    "mime": mime,
                    "size_bytes": bytes.len(),
                    "width": width,
                    "height": height,
                    "sha256": digest_hex,
                    "palette": palette,
                    "orientation": orientation,
                    "layout_summary": layout_summary,
                    "tags": tags,
                    "library_entity_type": "screen",
                    "library_entity_id": screen_id,
                    "extraction_provider": analysis.map(|a| a.provider.clone()),
                }));
            }
            tx.commit().map_err(|e| AppError::Storage(e.to_string()))?;
        }

        let knowledge = KnowledgeService::new(self.store(), Box::new(SystemClock));
        let app_record = knowledge.record_machine_observation(
            &app_id,
            EntityKind::App,
            app_observation.clone(),
            0.9,
        )?;
        let app_body = serde_json::json!({
            "竞品应用": app_name,
            "发布者": request.app.publisher.trim(),
            "分类": request.app.category.trim(),
            "平台": platforms,
            "来源": request.app.source_url.trim(),
            "截图数量": request.screenshots.len(),
            "权利依据": origin.as_str(),
            "权利声明": declaration,
        })
        .to_string();
        upsert_document(
            self.store(),
            &LibraryRecord {
                entity_type: "app".into(),
                entity_id: app_id.clone(),
                title: format!("{app_name} · 竞品应用"),
                body: app_body,
                tags: normalized_tags(
                    &[request.app.category.clone()],
                    &["竞品", "竞品应用", app_name],
                ),
                provenance: serde_json::json!({
                    "kind": "competitor_screenshot_extraction",
                    "project_id": project_id.as_str(),
                    "source_id": source_id.as_str(),
                    "policy_snapshot_id": policy_id.as_str(),
                    "rights_basis": origin.as_str(),
                    "rights_declaration": declaration,
                    "source_url": request.app.source_url.trim(),
                    "reference_version": app_record.version,
                }),
                rights_state: "approved".into(),
                can_index_text: true,
                confidence: 0.9,
                policy_snapshot_id: Some(policy_id.as_str().to_string()),
                updated_at: now,
            },
        )?;

        let mut screen_documents = Vec::new();
        for pending in pending_screens {
            let record = knowledge.record_machine_observation(
                &pending.screen_id,
                pending.entity_kind,
                pending.observation.clone(),
                0.8,
            )?;
            self.store()
                .conn()
                .execute(
                    "INSERT OR IGNORE INTO reference_evidence_links(entity_id, evidence_id, created_by, created_at) VALUES (?1,?2,'agent_host',?3)",
                    params![pending.screen_id, pending.evidence_id, now.to_rfc3339()],
                )
                .map_err(|e| AppError::Storage(e.to_string()))?;
            upsert_document(
                self.store(),
                &LibraryRecord {
                    entity_type: "screen".into(),
                    entity_id: pending.screen_id.clone(),
                    title: format!("{app_name} · {}", pending.title),
                    body: pending.body,
                    tags: pending.tags.clone(),
                    provenance: serde_json::json!({
                        "kind": "competitor_screenshot",
                        "project_id": project_id.as_str(),
                        "app_id": app_id,
                        "asset_id": pending.observation.get("asset_id"),
                        "sha256": pending.observation.get("sha256"),
                        "source_id": source_id.as_str(),
                        "policy_snapshot_id": policy_id.as_str(),
                        "rights_basis": origin.as_str(),
                        "rights_declaration": declaration,
                        "source_url": request.app.source_url.trim(),
                        "reference_version": record.version,
                        "evidence_id": pending.evidence_id,
                    }),
                    rights_state: "approved".into(),
                    can_index_text: true,
                    confidence: 0.8,
                    policy_snapshot_id: Some(policy_id.as_str().to_string()),
                    updated_at: now,
                },
            )?;
            screen_documents.push(pending.screen_id);
        }

        Ok(serde_json::json!({
            "project_id": project_id.as_str(),
            "app": {
                "id": app_id,
                "name": app_name,
                "entity_type": "app",
                "library_entity_id": app_id,
                "reference_version": app_record.version,
            },
            "source_id": source_id.as_str(),
            "policy_snapshot_id": policy_id.as_str(),
            "extracted_count": screenshot_results.len(),
            "screens": screenshot_results,
            "screen_entity_ids": screen_documents,
            "rights_basis": origin.as_str(),
        }))
    }
}

#[allow(dead_code)]
fn _keep_imports(_: BTreeMap<String, String>, _: PathBuf) {}
