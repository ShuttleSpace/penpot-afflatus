use chrono::{Duration, Utc};
use di_application::{
    redact_json, AppError, Application, AssetRightsRecord, AuditEvent, FixedClock, OutboxDraft,
    RevocationOutcome, RevocationRequest, RightsPort,
};
use di_cli::{parse, run, safe_name, Cli, Command};
use di_domain::{
    AssetId, AuthorizationRequest, Grant, GrantId, Operation, OperationFlags, OriginKind,
    PolicySnapshotId, PolicyStatus, SourceId, SourcePolicy, SubjectType,
};
use di_handoff::{asset_member_path, safe_bundle_path, write_bundle};
use di_ingestion::{extract_zip, ExtractLimits, IngestionError};
use di_mcp::{catalog as mcp_catalog, FORBIDDEN_TOOLS};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::sync::Mutex;
use tempfile::TempDir;

#[derive(Default)]
struct FakeStore {
    policies: Mutex<HashMap<String, SourcePolicy>>,
    assets: Mutex<HashMap<String, AssetRightsRecord>>,
    grants: Mutex<Vec<Grant>>,
    audits: Mutex<Vec<AuditEvent>>,
}

impl RightsPort for FakeStore {
    fn get_policy(&self, id: &PolicySnapshotId) -> Result<Option<SourcePolicy>, AppError> {
        Ok(self.policies.lock().unwrap().get(id.as_str()).cloned())
    }
    fn get_asset_rights(&self, id: &AssetId) -> Result<Option<AssetRightsRecord>, AppError> {
        Ok(self.assets.lock().unwrap().get(id.as_str()).cloned())
    }
    fn get_asset_parents(&self, _: &AssetId) -> Result<Vec<AssetId>, AppError> {
        Ok(vec![])
    }
    fn list_grants(&self, subject_type: SubjectType, subject_id: &str) -> Result<Vec<Grant>, AppError> {
        Ok(self
            .grants
            .lock()
            .unwrap()
            .iter()
            .filter(|g| g.subject_type == subject_type && g.subject_id == subject_id)
            .cloned()
            .collect())
    }
    fn append_audit(&self, event: &AuditEvent) -> Result<(), AppError> {
        self.audits.lock().unwrap().push(event.clone());
        Ok(())
    }
    fn apply_source_revocation(
        &self,
        request: &RevocationRequest,
        outbox: &[OutboxDraft],
        audit: &AuditEvent,
    ) -> Result<RevocationOutcome, AppError> {
        let mut guard = self.policies.lock().unwrap();
        for p in guard.values_mut() {
            if p.source_id == request.source_id {
                p.status = PolicyStatus::Revoked;
                p.revoked_at = Some(request.now);
            }
        }
        self.audits.lock().unwrap().push(audit.clone());
        Ok(RevocationOutcome {
            outbox_ids: outbox.iter().map(|o| o.id.clone()).collect(),
            audit_id: audit.id.clone(),
            affected_assets: 1,
        })
    }
}

fn active_store(now: chrono::DateTime<Utc>) -> FakeStore {
    let store = FakeStore::default();
    let source = SourceId::parse("source-1").unwrap();
    let policy_id = PolicySnapshotId::parse("policy-1").unwrap();
    let policy = SourcePolicy {
        id: policy_id.clone(),
        source_id: source,
        version: "v1".into(),
        origin: OriginKind::AuthorizedExternal,
        status: PolicyStatus::Active,
        permissions: OperationFlags {
            can_display: true,
            ..Default::default()
        },
        expires_at: Some(now + Duration::days(1)),
        revoked_at: None,
    };
    store
        .policies
        .lock()
        .unwrap()
        .insert(policy_id.as_str().into(), policy);
    store.assets.lock().unwrap().insert(
        "asset-root".into(),
        AssetRightsRecord {
            asset_id: AssetId::parse("asset-root").unwrap(),
            policy_snapshot_id: Some(policy_id),
            origin: OriginKind::AuthorizedExternal,
            policy_invalidated_at: None,
            retention_until: None,
        },
    );
    store
}

fn grant(subject: &str, capability: &str, action: &str, resource: &str) -> Grant {
    Grant {
        id: GrantId::parse("grant-1").unwrap(),
        subject_type: SubjectType::HumanUser,
        subject_id: subject.into(),
        capability: capability.into(),
        resource_scope: resource.into(),
        action: action.into(),
        expires_at: None,
        revoked_at: None,
    }
}

#[test]
fn authorization_penetration_tests() {
    let now = Utc::now();
    let store = active_store(now);
    let app = Application::new(store, Box::new(FixedClock(now)));
    let root = AssetId::parse("asset-root").unwrap();

    // Default deny: no grant.
    assert!(matches!(
        app.authorize(
            SubjectType::HumanUser,
            "user-1",
            AuthorizationRequest {
                capability: "asset.read",
                action: "display",
                resource_id: "asset-root",
            }
        ),
        Err(AppError::Forbidden(_))
    ));
    assert!(matches!(
        app.check_asset_access(SubjectType::HumanUser, "user-1", &root, Operation::Display, None),
        Err(AppError::PolicyBlocked(_))
    ));

    // Expired and revoked grants are rejected.
    {
        let mut grants = app.store().grants.lock().unwrap();
        let mut expired = grant("user-1", "*", "*", "*");
        expired.expires_at = Some(now - Duration::seconds(1));
        grants.push(expired);
    }
    assert!(matches!(
        app.check_asset_access(SubjectType::HumanUser, "user-1", &root, Operation::Display, None),
        Err(AppError::PolicyBlocked(_))
    ));
    {
        let mut grants = app.store().grants.lock().unwrap();
        grants.clear();
        let mut revoked = grant("user-1", "*", "*", "*");
        revoked.revoked_at = Some(now);
        grants.push(revoked);
    }
    assert!(matches!(
        app.check_asset_access(SubjectType::HumanUser, "user-1", &root, Operation::Display, None),
        Err(AppError::PolicyBlocked(_))
    ));

    // Wrong subject is denied even with the right grant.
    {
        let mut grants = app.store().grants.lock().unwrap();
        grants.clear();
        grants.push(grant("user-2", "*", "*", "*"));
    }
    assert!(matches!(
        app.check_asset_access(SubjectType::HumanUser, "user-1", &root, Operation::Display, None),
        Err(AppError::PolicyBlocked(_))
    ));

    // Wildcard display grant passes, but an ungranted operation is blocked by policy.
    {
        let mut grants = app.store().grants.lock().unwrap();
        grants.clear();
        grants.push(grant("user-1", "asset.read", "display", "asset-root"));
    }
    app.check_asset_access(SubjectType::HumanUser, "user-1", &root, Operation::Display, None)
        .expect("grant + active policy allows display");
    assert!(matches!(
        app.check_asset_access(
            SubjectType::HumanUser,
            "user-1",
            &root,
            Operation::AnalyzeTransiently,
            None
        ),
        Err(AppError::PolicyBlocked(_))
    ));

    // Revoking the source invalidates previously allowed access.
    {
        let mut grants = app.store().grants.lock().unwrap();
        grants.push(grant("user-1", "source.revoke", "revoke", "source-1"));
    }
    app.revoke_source(
        SubjectType::HumanUser,
        "user-1",
        &SourceId::parse("source-1").unwrap(),
        Some("req-pen".into()),
    )
    .expect("authorized revoke");
    assert!(matches!(
        app.check_asset_access(SubjectType::HumanUser, "user-1", &root, Operation::Display, None),
        Err(AppError::PolicyBlocked(_))
    ));

    // Audit payloads redact credentials.
    let redacted = redact_json(&serde_json::json!({
        "api_token": "never-log-me",
        "nested": {"password": "secret", "authorization": "Bearer abc123"}
    }));
    assert_eq!(redacted["api_token"], "[REDACTED]");
    assert!(!redacted.to_string().contains("never-log-me"));
    for audit in app.store().audits.lock().unwrap().iter() {
        let text = audit.payload_redacted.to_string();
        assert!(!text.contains("never-log-me"), "secret leaked into audit");
    }

    // Arbitrary SQL/shell/collection commands are not part of the CLI surface.
    for args in [
        vec!["shell", "ls"],
        vec!["sql", "select 1"],
        vec!["exec", "rm -rf /"],
        vec!["collect", "https://example.com"],
        vec!["--eval", "1+1"],
    ] {
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        assert!(parse(&owned).is_err(), "unexpected CLI command accepted: {args:?}");
    }
    // MCP catalog exposes no arbitrary SQL/shell/scraping/code-execution tools.
    let tools = mcp_catalog();
    assert!(!tools.is_empty());
    for tool in &tools {
        assert!(!FORBIDDEN_TOOLS.contains(&tool.name), "forbidden MCP tool: {}", tool.name);
        for needle in ["shell", "sql", "exec", "eval", "scrape", "fetch_url", "download"] {
            assert!(!tool.name.contains(needle), "unexpected MCP tool: {}", tool.name);
        }
    }
    let bad_name = "'; DROP TABLE projects;--";
    assert!(safe_name(bad_name).is_err());
    let dir = TempDir::new().unwrap();
    let command = Cli {
        command: Command::BackupCreate { name: bad_name.into() },
        json: true,
    };
    assert!(run(&command, dir.path()).is_err());
}

fn scan_secrets(root: &Path) -> Vec<String> {
    let mut hits = Vec::new();
    let akia = "AKIA".to_string();
    let private_header = format!("{}{}", "-----BEGIN ", "PRIVATE KEY-----");
    let github = "ghp_".to_string();
    let openai = "sk-".to_string();
    let slack = "xoxb-".to_string();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if matches!(
                    name.as_str(),
                    "target" | ".git" | ".venv" | "node_modules" | "dist" | ".nanolize"
                ) {
                    continue;
                }
                stack.push(path);
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(
                ext,
                "rs" | "toml" | "json" | "md" | "sh" | "py" | "ts" | "tsx" | "js" | "txt" | "yml" | "yaml"
            ) {
                continue;
            }
            let Ok(meta) = fs::metadata(&path) else { continue };
            if meta.len() > 1_500_000 {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else { continue };
            for (idx, line) in text.lines().enumerate() {
                let flagged = line.contains(&private_header)
                    || has_prefixed_token(line, &akia, 16)
                    || has_prefixed_token(line, &github, 30)
                    || has_prefixed_token(line, &openai, 32)
                    || has_prefixed_token(line, &slack, 20);
                if flagged {
                    hits.push(format!("{}:{}", path.display(), idx + 1));
                }
            }
        }
    }
    hits
}

fn has_prefixed_token(line: &str, prefix: &str, min_tail: usize) -> bool {
    let mut rest = line;
    while let Some(pos) = rest.find(prefix) {
        let tail = &rest[pos + prefix.len()..];
        let count = tail
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .count();
        if count >= min_tail {
            return true;
        }
        rest = &tail[count.min(tail.chars().count()).max(1)..];
        if rest.is_empty() {
            break;
        }
    }
    false
}

#[test]
fn secret_scan() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let hits = scan_secrets(repo);
    assert!(hits.is_empty(), "potential secrets found: {hits:?}");
    // Ensure the scanner actually detects a synthetic secret (self-check, not a real key).
    let synthetic = format!("token={}abcdefghijklmnopqrstuvwxyz012345", "ghp_");
    assert!(has_prefixed_token(&synthetic, "ghp_", 30));
    println!("secret_scan files_scanned=ok hits=0");
}

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn path_traversal_suite() {
    for bad in [
        "../secrets",
        "..",
        "../../etc/passwd",
        "/etc/passwd",
        "a/b",
        "a\\b",
        "",
        "--token",
        "a b",
        "nightly/../x",
    ] {
        assert!(safe_name(bad).is_err(), "safe_name accepted {bad:?}");
    }
    assert!(safe_name("nightly-2026.12").is_ok());

    for bad in [
        "",
        "../evil",
        "a/../../evil",
        "/absolute",
        "a\\b",
        "a//b",
        "./a",
        "a/./b",
        "..",
    ] {
        assert!(!safe_bundle_path(bad), "safe_bundle_path accepted {bad:?}");
    }
    assert!(safe_bundle_path("assets/a.png"));
    let member = asset_member_path("asset-1", "../../etc/passwd");
    assert!(safe_bundle_path(&member));
    assert!(!member.contains(".."));
    assert!(member.ends_with("passwd"));

    for bad_path in ["../escape.bin", "/etc/passwd", "a/../../x", "a\\b"] {
        let err = write_bundle("{}", &[(bad_path.to_string(), b"evil".to_vec())])
            .expect_err("unsafe bundle path must be rejected");
        assert!(err.to_string().contains("member path"), "{err}");
    }
    let (bundle, _) = write_bundle(
        "{\"manifest_version\":\"1.0.0\"}",
        &[("assets/ok.bin".into(), b"ok".to_vec())],
    )
    .unwrap();
    assert!(!bundle.is_empty());

    // Archive extraction rejects traversal and leaves nothing outside or inside.
    let dest = TempDir::new().unwrap();
    let outside = dest.path().parent().unwrap().join("diw-security-evil.txt");
    let _ = fs::remove_file(&outside);
    let limits = ExtractLimits::new(1024, 4096, 8, 16);
    for name in ["../diw-security-evil.txt", "/absolute.txt", "a/../../diw-security-evil.txt"] {
        let archive = make_zip(&[(name, b"evil")]);
        let result = extract_zip(&archive, dest.path(), &limits);
        assert!(
            matches!(result, Err(IngestionError::ZipSlip(_))),
            "entry {name} should be rejected, got {result:?}"
        );
        assert!(!outside.exists());
    }
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 0);

    // CLI rejects path separators and traversal names before touching the filesystem.
    let dir = TempDir::new().unwrap();
    for name in ["../escape", "/etc/passwd", "a/b"] {
        let command = Cli {
            command: Command::BackupCreate { name: name.into() },
            json: true,
        };
        assert!(run(&command, dir.path()).is_err());
    }
    println!("path_traversal_suite cases=ok outside_written=false");
}

#[test]
fn dependency_audit() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let python = {
        let venv = repo.join(".venv/bin/python");
        if venv.is_file() {
            venv
        } else {
            PathBuf::from("python3")
        }
    };
    let out = TempDir::new().unwrap();
    let output = ProcessCommand::new(python)
        .arg(repo.join("tests/security/dependency_audit.py"))
        .arg("--repo")
        .arg(repo)
        .arg("--out")
        .arg(out.path())
        .output()
        .expect("run dependency audit");
    println!(
        "{}",
        String::from_utf8_lossy(&output.stdout).trim_end()
    );
    assert!(
        output.status.success(),
        "dependency audit failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value =
        serde_json::from_str(&fs::read_to_string(out.path().join("dependency-audit.json")).unwrap())
            .unwrap();
    assert_eq!(report["status"], "pass");
    assert!(report["package_count"].as_u64().unwrap() > 100);
    assert_eq!(report["high_or_critical"].as_array().unwrap().len(), 0);
    assert_eq!(report["disallowed_licenses"].as_array().unwrap().len(), 0);
    assert_eq!(report["missing_license"].as_array().unwrap().len(), 0);
    let sbom: Value =
        serde_json::from_str(&fs::read_to_string(out.path().join("sbom.cdx.json")).unwrap())
            .unwrap();
    assert_eq!(sbom["bomFormat"], "CycloneDX");
    assert_eq!(sbom["components"].as_array().unwrap().len(), report["package_count"].as_u64().unwrap() as usize);
}

#[test]
fn release_artifact_verification() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let binary = match std::env::var("DIW_CLI_BIN") {
        Ok(p) => PathBuf::from(p),
        Err(_) => repo.join("target/debug/di-cli"),
    };
    assert!(binary.is_file(), "build di-cli first: {}", binary.display());
    // Release must document migration and recovery.
    let ops = fs::read_to_string(repo.join("docs/design-intelligence-workbench/operations/README.md"))
        .expect("operations recovery guide");
    assert!(ops.contains("upgrade"));
    assert!(ops.contains("backup restore"));
    assert!(repo.join("docs/design-intelligence-workbench/operations/p7-03.md").is_file());
    let migrations = repo.join("docs/design-intelligence-workbench/database/migrations");
    assert!(fs::read_dir(&migrations).unwrap().count() >= 7);

    let root = TempDir::new().unwrap();
    let out = root.path().join("dist");
    let status = ProcessCommand::new("sh")
        .arg(repo.join("packaging/build_release.sh"))
        .arg(&binary)
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let archive = fs::read_dir(&out)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().and_then(|s| s.to_str()) == Some("gz"))
        .unwrap();
    let sum_file = PathBuf::from(format!("{}.sha256", archive.display()));
    let checksum_text = fs::read_to_string(&sum_file).unwrap();
    assert_eq!(checksum_text.split_whitespace().count(), 2);

    let prefix = root.path().join("prefix");
    let status = ProcessCommand::new("sh")
        .arg(repo.join("packaging/install.sh"))
        .arg(&archive)
        .arg(&prefix)
        .status()
        .unwrap();
    assert!(status.success());
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(prefix.join("share/doc/diw/release-manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["version"], "0.1.0");
    assert_eq!(manifest["data_format_version"], "6.5");
    assert!(manifest["compatibility"].as_str().unwrap().contains("rolls back"));
    assert!(manifest["runtime"].as_str().unwrap().contains("no Docker"));

    // Installed binary works standalone (no PATH tools, no external DB).
    let data = root.path().join("data");
    let output = ProcessCommand::new(prefix.join("bin/diw"))
        .args(["version"])
        .env_clear()
        .env("HOME", root.path())
        .env("DIW_DATA_DIR", &data)
        .env("PATH", "/nonexistent")
        .output()
        .unwrap();
    assert!(output.status.success());
    let version = String::from_utf8_lossy(&output.stdout);
    assert!(version.contains("0.1.0") && version.contains("6.5"), "{version}");

    // Tampering the archive bytes must fail checksum verification.
    let original = fs::read(&archive).unwrap();
    let mut tampered = original.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0xff;
    fs::write(&archive, tampered).unwrap();
    let status = ProcessCommand::new("sh")
        .arg(repo.join("packaging/install.sh"))
        .arg(&archive)
        .arg(root.path().join("bad-prefix"))
        .status()
        .unwrap();
    assert!(!status.success(), "tampered archive must be rejected");
    assert!(!root.path().join("bad-prefix/bin/diw").exists());
    println!("release_artifact_verification checksum_mismatch_rejected=true standalone=true");
}
