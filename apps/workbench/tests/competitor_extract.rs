use di_retrieval::LibraryQuery;
use di_workbench::competitor::{
    CompetitorAppInput, CompetitorExtractionRequest, CompetitorScreenshotInput,
    CompetitorVisualInput,
};
use di_workbench::phase2::Workspace;
use std::path::PathBuf;
use tempfile::tempdir;

const PNG_1X1: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

fn shot(filename: &str, title: &str) -> CompetitorScreenshotInput {
    CompetitorScreenshotInput {
        filename: filename.into(),
        data_url: format!("data:image/png;base64,{PNG_1X1}"),
        title: title.into(),
        screen_type: "auth".into(),
        description: "手机号验证码登录界面".into(),
        extracted_text: "手机号 验证码 登录 注册 忘记密码".into(),
        layout_summary: "居中表单，上方品牌区，下方主按钮".into(),
        tags: vec!["登录".into(), "验证码".into()],
        visual: Some(CompetitorVisualInput {
            palette: vec!["#2E5D50".into(), "#F4F1E8".into()],
            avg_luminance: Some(0.82),
            contrast: Some(0.64),
            orientation: Some("portrait".into()),
        }),
    }
}

fn request(
    project_id: &str,
    screenshots: Vec<CompetitorScreenshotInput>,
) -> CompetitorExtractionRequest {
    CompetitorExtractionRequest {
        project_id: project_id.into(),
        app: CompetitorAppInput {
            name: "竞品示例 App".into(),
            publisher: "示例科技".into(),
            category: "效率".into(),
            platforms: vec!["iOS".into()],
            source_url: "https://example.com/app".into(),
        },
        rights_basis: "authorized_external".into(),
        rights_declaration: "用户确认拥有使用该截图进行研究与入库的授权".into(),
        screenshots,
    }
}

#[test]
fn competitor_screenshot_extraction_persists_and_indexes_library() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("workbench.sqlite3");
    let assets = dir.path().join("assets");
    let ws = Workspace::open(&db, &migrations_dir()).unwrap();
    let project = ws.create_project("竞品研究").unwrap();

    let out = ws
        .extract_competitor_screenshots(
            request(project.id.as_str(), vec![shot("login.png", "登录页")]),
            &assets,
            "competitor-library",
        )
        .unwrap();
    assert_eq!(out["extracted_count"], 1);
    assert_eq!(out["app"]["name"], "竞品示例 App");
    assert_eq!(out["screens"][0]["width"], 1);
    assert_eq!(out["screens"][0]["orientation"], "portrait");
    let screen_id = out["screens"][0]["screen_id"].as_str().unwrap().to_string();

    let page = ws
        .library_search(
            &LibraryQuery {
                text: Some("验证码".into()),
                entity_types: vec!["screen".into()],
                ..Default::default()
            },
            None,
            20,
        )
        .unwrap();
    assert!(page.items.iter().any(|item| item.entity_id == screen_id));
    let detail = ws.library_detail("screen", &screen_id).unwrap();
    assert!(detail.record.provenance["asset_id"].as_str().is_some());
    assert_eq!(detail.record.provenance["kind"], "competitor_screenshot");
    assert!(detail.record.body.contains("手机号验证码登录界面"));

    // Same bytes are deduplicated at the asset layer while producing a new screen record.
    let out2 = ws
        .extract_competitor_screenshots(
            request(
                project.id.as_str(),
                vec![shot("login-copy.png", "登录页副本")],
            ),
            &assets,
            "competitor-library",
        )
        .unwrap();
    assert_eq!(
        out2["screens"][0]["asset_id"],
        out["screens"][0]["asset_id"]
    );
    assert_ne!(
        out2["screens"][0]["screen_id"],
        out["screens"][0]["screen_id"]
    );
    let conn = rusqlite::Connection::open(&db).unwrap();
    let asset_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
        .unwrap();
    assert_eq!(asset_count, 1);
    let screen_asset_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM screen_assets", [], |r| r.get(0))
        .unwrap();
    assert_eq!(screen_asset_count, 2);
}

#[test]
fn competitor_screenshot_extraction_rejects_invalid_rights_or_image() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("workbench.sqlite3");
    let ws = Workspace::open(&db, &migrations_dir()).unwrap();
    let project = ws.create_project("竞品研究").unwrap();

    let mut bad_rights = request(project.id.as_str(), vec![shot("login.png", "登录页")]);
    bad_rights.rights_basis = "unknown".into();
    assert!(
        ws.extract_competitor_screenshots(bad_rights, &dir.path().join("a"), "competitor-library")
            .is_err()
    );

    let mut bad_image = request(project.id.as_str(), vec![shot("login.png", "登录页")]);
    bad_image.screenshots[0].data_url = "data:image/png;base64,%%%not-base64%%%".into();
    assert!(
        ws.extract_competitor_screenshots(bad_image, &dir.path().join("b"), "competitor-library")
            .is_err()
    );
}
