use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn manifest(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).expect("manifest readable")
}

#[test]
fn dependency_architecture_test() {
    let domain = manifest("crates/domain/Cargo.toml");
    for forbidden in [
        "rusqlite", "sqlx", "tokio", "axum", "rmcp", "reqwest", "gpui", "gpuikit", "penpot",
    ] {
        assert!(
            !domain.contains(forbidden),
            "domain must not depend on {forbidden}"
        );
    }
    let application = manifest("crates/application/Cargo.toml");
    assert!(application.contains("di-domain"));
    for forbidden in ["rusqlite", "sqlx", "axum", "rmcp", "gpui"] {
        assert!(
            !application.contains(forbidden),
            "application must not depend on {forbidden}"
        );
    }
    let contracts = manifest("crates/contracts/Cargo.toml");
    assert!(!contracts.contains("di-storage"));
    assert!(!contracts.contains("rusqlite"));
    let storage = manifest("crates/storage/Cargo.toml");
    assert!(!storage.contains("gpui"));
    for rel in [
        "crates/domain/src/lib.rs",
        "crates/application/src/lib.rs",
        "crates/contracts/src/lib.rs",
        "crates/storage/src/lib.rs",
        "crates/asset-store/src/lib.rs",
        "crates/ingestion/src/lib.rs",
        "crates/jobs/src/lib.rs",
        "apps/workbench/src/lib.rs",
    ] {
        let src = fs::read_to_string(root().join(rel)).expect("source readable");
        assert!(
            src.lines()
                .any(|l| !l.trim().is_empty() && !l.trim().starts_with("//")),
            "module must be non-empty and carry responsibility: {rel}"
        );
    }
}

#[test]
fn all_transports_share_application_facade() {
    let lib = fs::read_to_string(root().join("apps/workbench/src/lib.rs")).unwrap();
    for adapter in ["Desktop", "Cli", "Rest", "Mcp"] {
        assert!(lib.contains(adapter), "missing adapter variant {adapter}");
    }
    assert!(lib.contains("Application<S>"));
    assert!(lib.contains("self.facade.authorize"));
    assert!(lib.contains("self.facade"));
    assert!(!lib.contains("rusqlite"));
}
