use di_contracts::*;
use serde_json::json;
use std::fs;
use std::path::PathBuf;

fn schema_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/contracts/schemas/rust")
}

#[test]
fn schema_generation_diff() {
    let dir = tempfile::tempdir().unwrap();
    generate_snapshots(dir.path()).unwrap();
    for name in [
        "meta",
        "error",
        "project",
        "source-policy",
        "asset",
        "design-brief",
        "penpot-operation",
        "job",
        "workflow-task",
        "workflow-run",
        "audit-event",
        "verification-event",
        "changeset",
    ] {
        let generated = fs::read_to_string(dir.path().join(format!("{name}.schema.json"))).unwrap();
        let golden = fs::read_to_string(schema_dir().join(format!("{name}.schema.json"))).unwrap();
        assert_eq!(generated, golden, "schema drift in {name}");
    }
    let page = serde_json::to_string_pretty(&page_schema()).unwrap() + "\n";
    assert_eq!(
        page,
        fs::read_to_string(schema_dir().join("page.schema.json")).unwrap()
    );
    let env = serde_json::to_string_pretty(&success_envelope_schema()).unwrap() + "\n";
    assert_eq!(
        env,
        fs::read_to_string(schema_dir().join("success-envelope.schema.json")).unwrap()
    );

    let schemas = all_schemas();
    for (name, schema) in &schemas {
        assert_eq!(
            schema["$id"],
            json!(format!("{SCHEMA_BASE}{name}.schema.json"))
        );
        assert_eq!(schema["x-contract-version"], json!(CONTRACT_VERSION));
        assert!(schema.get("title").is_some());
    }
    let meta = &schemas["meta"];
    assert_eq!(
        meta["properties"]["server_time"]["format"],
        json!("date-time")
    );
}

#[test]
fn jsonschema_positive_negative_fixtures() {
    let project = json!({
        "id": "project-1",
        "name": "Demo",
        "status": "active",
        "platforms": ["ios", "web"],
        "version": 1,
        "created_at": "2026-01-01T00:00:00Z",
        "updated_at": "2026-01-01T00:00:00Z"
    });
    let parsed: ProjectDto = serde_json::from_value(project.clone()).unwrap();
    assert!(parsed.validate().is_ok());
    let mut bad = project.clone();
    bad["id"] = json!("-bad");
    assert!(serde_json::from_value::<ProjectDto>(bad).is_err());
    let mut bad = project.clone();
    bad["status"] = json!("Active");
    assert!(serde_json::from_value::<ProjectDto>(bad).is_err());
    let mut bad = project;
    bad["unknown"] = json!(true);
    assert!(serde_json::from_value::<ProjectDto>(bad).is_err());

    let error = json!({
        "error": {"code": "NOT_FOUND", "message": "missing", "retryable": false},
        "meta": {"request_id": "req-1", "api_version": "v1", "server_time": "2026-01-01T00:00:00Z"}
    });
    let parsed: ApiErrorEnvelope = serde_json::from_value(error.clone()).unwrap();
    assert_eq!(parsed.error.code, "NOT_FOUND");
    let mut bad = error;
    bad["error"]["retryable"] = json!("no");
    assert!(serde_json::from_value::<ApiErrorEnvelope>(bad).is_err());

    assert!(IdDto::new("bad id").is_err());
    assert!(Sha256Dto::new("ABC").is_err());
    assert!(ConfidenceDto::new(f32::NAN).is_err());
    assert!(ConfidenceDto::new(1.01).is_err());
    assert_eq!(ConfidenceDto::new(0.5).unwrap().value(), 0.5);

    let op = json!({
        "operation_id": "op-1",
        "type": "create_frame",
        "target_ref": "page-1",
        "payload": {"name": "Frame", "x": 0.0, "y": 0.0, "width": 320.0, "height": 640.0, "layout_mode": "grid"},
        "risk": "low"
    });
    let parsed: PenpotOperationDto = serde_json::from_value(op).unwrap();
    assert!(parsed.validate().is_ok());
}

#[test]
fn snake_case_enum_dates_hash_confidence_validation() {
    let b = json!({"id":"changeset-1","base_snapshot_hash":"a".repeat(64),"content_hash":"b".repeat(64),"operations":[],"status":"draft"});
    let c: ChangeSetDto = serde_json::from_value(b).unwrap();
    assert_eq!(c.status, "draft");
    assert_eq!(c.base_snapshot_hash.as_str().len(), 64);
    assert!(serde_json::to_value(&c).unwrap()["base_snapshot_hash"].is_string());
    let p: ProjectDto = serde_json::from_value(json!({"id":"project-1","name":"Demo","status":"draft","platforms":["desktop"],"version":1,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-02T01:02:03+00:00"})).unwrap();
    let val = serde_json::to_value(&p).unwrap();
    assert_eq!(val["created_at"], json!("2026-01-01T00:00:00Z"));
    assert_eq!(val["status"], json!("draft"));
    assert!(serde_json::from_value::<ProjectDto>(json!({"id":"project-1","name":"","status":"draft","platforms":[],"version":1,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-01T00:00:00Z"})).unwrap().validate().is_err());
    let page = PageDto {
        items: vec![1],
        next_cursor: None,
        limit: 200,
    };
    assert!(page.validate().is_ok());
    assert!(PageDto {
        items: vec![1],
        next_cursor: None,
        limit: 0
    }
    .validate()
    .is_err());
}
