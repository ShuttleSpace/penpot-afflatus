//! P5-01: capability matrix, version gating, session/secret handling and live Penpot contract.
use di_penpot::bridge::{BridgeError, PenpotBridge, RecordedBridge, ScriptBridge};
use di_penpot::capability::{CapabilityMatrix, CapabilityStatus, CAPABILITY_UNAVAILABLE};
use di_penpot::inspect::{has_mutation, session_ref, Gateway};
use di_penpot::session::{assert_redacted, redact, CredentialStore, MemoryStore, SessionRef};
use di_penpot::snapshot::{Snapshot, SnapshotShape};

fn ref_() -> SessionRef {
    session_ref(
        "sess-1",
        "http://localhost:9001",
        "file-1",
        "project-1",
        "diw.penpot.session.sess-1",
    )
}

#[test]
fn bridge_timeout_kills_helper_and_returns_transport_error() {
    #[cfg(unix)]
    {
        let mut bridge =
            ScriptBridge::new(vec!["sh".into(), "-c".into(), "sleep 5".into()], "file-1");
        bridge.timeout_ms = 80;
        let started = std::time::Instant::now();
        let error = bridge.version().unwrap_err();
        assert!(matches!(error, BridgeError::Transport(_)));
        assert!(error.to_string().contains("timed out"));
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }
}

#[test]
fn capability_version_fixture() {
    let matrix = CapabilityMatrix::verified_2_18();
    assert!(matrix.check_version("2.18.7").is_ok());
    assert!(matrix.check_version("v2.18.3").is_ok());
    let err = matrix.check_version("2.17.0").unwrap_err();
    assert_eq!(err.code, CAPABILITY_UNAVAILABLE);
    let err = matrix.check_version("3.0.0").unwrap_err();
    assert_eq!(err.code, CAPABILITY_UNAVAILABLE);
    assert_eq!(
        matrix.check_version("garbage").unwrap_err().code,
        CAPABILITY_UNAVAILABLE
    );

    // Only allowlisted operations whose capability is supported/partial may be authorized.
    assert_eq!(
        matrix.authorize_operation("create_frame").unwrap().name,
        "shape"
    );
    let text = matrix.authorize_operation("create_text").unwrap();
    assert_eq!(text.status, CapabilityStatus::Partial);
    assert!(text.degradation.is_some());
    assert_eq!(
        matrix
            .authorize_operation("raw_execute_code")
            .unwrap_err()
            .code,
        CAPABILITY_UNAVAILABLE
    );
    for operation in [
        "create_image",
        "create_component",
        "create_component_instance",
        "set_design_token",
        "set_prototype_interaction",
    ] {
        assert_eq!(
            matrix.authorize_operation(operation).unwrap_err().code,
            CAPABILITY_UNAVAILABLE,
            "{operation} has no verified compiler and must not be authorized"
        );
    }

    // A supported version connects; an unsupported version is refused before any call.
    let ok = Gateway::connect(RecordedBridge::new("2.18.7", vec![]), ref_()).unwrap();
    assert_eq!(ok.version(), "2.18.7");
    let bad = match Gateway::connect(RecordedBridge::new("2.17.0", vec![]), ref_()) {
        Ok(_) => panic!("expected version refusal"),
        Err(e) => e,
    };
    assert_eq!(bad.code(), CAPABILITY_UNAVAILABLE);
    assert!(bad.to_string().contains("CAPABILITY_UNAVAILABLE"));
}

#[test]
fn secret_storage_redaction_tests() {
    let store = MemoryStore::default();
    store.put("svc", "acct", "super-secret-value").unwrap();
    assert_eq!(store.get("svc", "acct").unwrap(), "super-secret-value");
    store.delete("svc", "acct").unwrap();
    assert!(store.get("svc", "acct").is_err());

    let red = redact("url?userToken=abc123&x=1 auth-token=zzz eyJhbGciOiJIUzI1.eyJzdWIiOiIx.sig");
    assert!(!red.contains("abc123"));
    assert!(!red.contains("zzz"));
    assert!(!red.contains("eyJhbGciOiJIUzI1"));
    assert!(red.contains("[REDACTED]"));
    assert!(red.contains("[REDACTED_JWT]"));
    assert!(assert_redacted(&red).is_ok());
    assert!(assert_redacted("auth-token=leaked").is_err());
    assert!(assert_redacted("eyJabc.eyJdef.ghi").is_err());

    let r = ref_();
    let redacted = r.redacted();
    assert!(redacted.contains("sess-1"));
    assert!(!redacted.contains("token"));
    assert!(assert_redacted(&redacted).is_ok());
}

#[test]
fn real_penpot_contract_tests() {
    if std::env::var("DIW_LIVE_PENPOT").as_deref() != Ok("1") {
        eprintln!("SKIP: DIW_LIVE_PENPOT=1 not set; live Penpot contract not executed");
        return;
    }
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let python = std::env::var("DIW_PYTHON")
        .unwrap_or_else(|_| root.join(".venv/bin/python").to_string_lossy().into_owned());
    let file = std::env::var("DIW_PENPOT_FILE_ID").unwrap_or_else(|_| {
        std::fs::read_to_string("/tmp/diw-penpot/phase5-file-id.txt")
            .expect("phase5 file id")
            .trim()
            .to_string()
    });
    let bridge = ScriptBridge::new(
        vec![
            python,
            root.join("tests/penpot/live_bridge.py")
                .to_string_lossy()
                .into_owned(),
        ],
        file.clone(),
    );
    let gateway = Gateway::connect(bridge, ref_()).expect("connect live penpot");
    assert_eq!(gateway.version(), "2.18.7");

    // Read-only inspection of the live file: fixed read template, no mutating verb, no writes.
    assert!(!has_mutation("const out = []; return out;"));
    assert!(has_mutation("const b = penpot.createBoard();"));
    let before = gateway.inspect_page(Some("DIW P5")).expect("inspect page");
    let again = gateway
        .inspect_page(Some("DIW P5"))
        .expect("inspect page again");
    assert_eq!(
        before.snapshot_hash, again.snapshot_hash,
        "inspection must not write"
    );
    assert!(before
        .shapes
        .iter()
        .any(|s| s.node_id.as_deref() == Some("frame-p5-1")));
    assert!(before
        .shapes
        .iter()
        .any(|s| s.node_id.as_deref() == Some("rect-p5-1")));

    // An operation outside the allowlist is refused without reaching Penpot.
    let fake = RecordedBridge::new("2.18.7", vec![]);
    let g2 = Gateway::connect(fake, ref_()).unwrap();
    let op = di_penpot::changeset::Operation {
        operation_id: "raw".into(),
        op_type: "raw_execute_code".into(),
        target_ref: "x".into(),
        payload: serde_json::json!({}),
        risk: di_penpot::changeset::Risk::Low,
        precondition: None,
        expected_result: None,
    };
    assert_eq!(
        g2.apply_operation(&op).unwrap_err().code(),
        CAPABILITY_UNAVAILABLE
    );
    assert_eq!(g2.bridge().calls(), 0);

    // The snapshot parser yields shapes and a stable hash.
    let shapes = vec![SnapshotShape {
        node_ref: "n1".into(),
        name: "Frame".into(),
        shape_type: "board".into(),
        x: 10.0,
        y: 20.0,
        width: 100.0,
        height: 80.0,
        parent_ref: None,
        node_id: Some("frame-1".into()),
        text: None,
        ..Default::default()
    }];
    let snap = Snapshot::from_shapes(&file, "DIW P5", shapes);
    assert_eq!(snap.shapes.len(), 1);
    assert_eq!(snap.snapshot_hash.len(), 64);
    println!(
        "live penpot version={} shapes={} snapshot_hash={}",
        gateway.version(),
        before.shapes.len(),
        before.snapshot_hash
    );
}
