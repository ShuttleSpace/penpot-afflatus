use di_retrieval::LibraryQuery;
use di_workbench::competitor::{
    CompetitorAppInput, CompetitorExtractionRequest, CompetitorScreenshotInput,
};
use di_workbench::extraction_provider::ExtractionProviderSettingsInput;
use di_workbench::phase2::Workspace;
use std::path::PathBuf;
use tempfile::tempdir;

const PNG_1X1: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

fn empty_shot() -> CompetitorScreenshotInput {
    CompetitorScreenshotInput {
        filename: "home.png".into(),
        data_url: format!("data:image/png;base64,{PNG_1X1}"),
        title: String::new(),
        screen_type: String::new(),
        description: String::new(),
        extracted_text: String::new(),
        layout_summary: String::new(),
        tags: vec![],
        visual: None,
    }
}

fn request(project_id: &str) -> CompetitorExtractionRequest {
    CompetitorExtractionRequest {
        project_id: project_id.into(),
        app: CompetitorAppInput {
            name: "本地 OCR 测试 App".into(),
            publisher: "测试".into(),
            category: "效率".into(),
            platforms: vec!["iOS".into()],
            source_url: "https://example.com/app".into(),
        },
        rights_basis: "user_owned".into(),
        rights_declaration: "用户自有测试截图".into(),
        screenshots: vec![empty_shot()],
    }
}

#[test]
fn settings_default_to_disabled_and_validate_modes() {
    let dir = tempdir().unwrap();
    let ws = Workspace::open(&dir.path().join("wb.sqlite3"), &migrations_dir()).unwrap();
    let initial = ws.get_extraction_settings().unwrap();
    assert_eq!(initial.mode, "disabled");
    assert!(!initial.has_api_key);

    // Invalid mode is rejected.
    assert!(ws
        .save_extraction_settings(ExtractionProviderSettingsInput {
            mode: Some("nope".into()),
            ..Default::default()
        })
        .is_err());

    // Local command path must be fixed and cannot contain inline arguments.
    assert!(ws
        .save_extraction_settings(ExtractionProviderSettingsInput {
            mode: Some("local_command".into()),
            local_command: Some("/bin/echo --foo".into()),
            ..Default::default()
        })
        .is_err());

    // Cloud provider requires explicit external transfer confirmation and https endpoint.
    assert!(ws
        .save_extraction_settings(ExtractionProviderSettingsInput {
            mode: Some("cloud_api".into()),
            cloud_endpoint: Some("https://api.example.com/v1".into()),
            cloud_model: Some("vision-model".into()),
            external_enabled: Some(false),
            ..Default::default()
        })
        .is_err());
    assert!(ws
        .save_extraction_settings(ExtractionProviderSettingsInput {
            mode: Some("cloud_api".into()),
            cloud_endpoint: Some("http://api.example.com/v1".into()),
            cloud_model: Some("vision-model".into()),
            external_enabled: Some(true),
            ..Default::default()
        })
        .is_err());

    let saved = ws
        .save_extraction_settings(ExtractionProviderSettingsInput {
            mode: Some("cloud_api".into()),
            cloud_endpoint: Some("https://api.example.com/v1".into()),
            cloud_model: Some("vision-model".into()),
            external_enabled: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(saved.mode, "cloud_api");
    assert_eq!(saved.cloud_model, "vision-model");
    assert!(saved.external_enabled);
}

#[test]
fn local_command_provider_fills_extracted_fields_before_ingestion() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("wb.sqlite3");
    let assets = dir.path().join("assets");
    let ws = Workspace::open(&db, &migrations_dir()).unwrap();
    let project = ws.create_project("提取设置测试").unwrap();

    let output = serde_json::json!({
        "model": "echo-ocr-test",
        "payload": {
            "screen_type": "home",
            "description": "首页顶部搜索与功能入口",
            "extracted_text": "搜索 首页 推荐 我的",
            "layout_summary": "顶部搜索栏，中部功能卡片",
            "tags": ["首页", "搜索"]
        },
        "confidence": 0.92,
        "regions": []
    });
    ws.save_extraction_settings(ExtractionProviderSettingsInput {
        mode: Some("local_command".into()),
        local_command: Some("/bin/echo".into()),
        local_args: Some(vec![output.to_string()]),
        ..Default::default()
    })
    .unwrap();
    let out = ws
        .extract_competitor_screenshots(request(project.id.as_str()), &assets, "competitor-library")
        .unwrap();
    let screen = &out["screens"][0];
    assert_eq!(screen["extraction_provider"]["mode"], "local_command");
    assert_eq!(screen["extraction_provider"]["model"], "echo-ocr-test");
    let screen_id = screen["screen_id"].as_str().unwrap().to_string();
    let detail = ws.library_detail("screen", &screen_id).unwrap();
    assert!(detail.record.body.contains("搜索 首页 推荐 我的"));
    assert!(detail.record.body.contains("顶部搜索栏"));
    assert!(detail.record.body.contains("首页"));
    let page = ws
        .library_search(
            &LibraryQuery {
                text: Some("推荐".into()),
                entity_types: vec!["screen".into()],
                ..Default::default()
            },
            None,
            20,
        )
        .unwrap();
    assert!(page.items.iter().any(|item| item.entity_id == screen_id));
}

#[test]
fn cloud_mode_without_confirmation_policy_blocks_extraction() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("wb.sqlite3");
    let ws = Workspace::open(&db, &migrations_dir()).unwrap();
    let project = ws.create_project("云端策略测试").unwrap();
    // Cloud settings cannot be saved without external confirmation; force mode via DB to verify
    // the execution-time guard as well.
    ws.store()
        .conn()
        .execute(
            "INSERT INTO extraction_provider_settings (id, mode, cloud_endpoint, cloud_model, external_enabled, updated_at)
             VALUES (1, 'cloud_api', 'https://api.example.com/v1', 'vision', 0, datetime('now'))",
            [],
        )
        .unwrap();
    let err = ws
        .extract_competitor_screenshots(
            request(project.id.as_str()),
            &dir.path().join("assets"),
            "competitor-library",
        )
        .unwrap_err();
    assert!(matches!(err, di_application::AppError::PolicyBlocked(_)));
}
