use chrono::{Duration, Utc};
use di_application::{
    redact_json, AppError, Application, AssetRightsRecord, AuditEvent, FixedClock, OutboxDraft,
    RevocationOutcome, RevocationRequest, RightsPort,
};
use di_domain::{
    AssetId, Grant, Operation, OperationFlags, OriginKind, PolicySnapshotId, PolicyStatus,
    SourceId, SourcePolicy, SubjectType,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct FakeStore {
    policies: Mutex<HashMap<String, SourcePolicy>>,
    assets: Mutex<HashMap<String, AssetRightsRecord>>,
    parents: Mutex<HashMap<String, Vec<AssetId>>>,
    grants: Mutex<Vec<Grant>>,
    audits: Arc<Mutex<Vec<AuditEvent>>>,
    revocation: Mutex<Option<(Vec<OutboxDraft>, AuditEvent)>>,
}

impl RightsPort for FakeStore {
    fn get_policy(&self, id: &PolicySnapshotId) -> Result<Option<SourcePolicy>, AppError> {
        Ok(self.policies.lock().unwrap().get(id.as_str()).cloned())
    }
    fn get_asset_rights(&self, id: &AssetId) -> Result<Option<AssetRightsRecord>, AppError> {
        Ok(self.assets.lock().unwrap().get(id.as_str()).cloned())
    }
    fn get_asset_parents(&self, id: &AssetId) -> Result<Vec<AssetId>, AppError> {
        Ok(self
            .parents
            .lock()
            .unwrap()
            .get(id.as_str())
            .cloned()
            .unwrap_or_default())
    }
    fn list_grants(&self, _: SubjectType, _: &str) -> Result<Vec<Grant>, AppError> {
        Ok(self.grants.lock().unwrap().clone())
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
        let mut affected = 0;
        for p in guard.values_mut() {
            if p.source_id == request.source_id {
                p.status = PolicyStatus::Revoked;
                p.revoked_at = Some(request.now);
                affected += 1;
            }
        }
        self.audits.lock().unwrap().push(audit.clone());
        self.revocation
            .lock()
            .unwrap()
            .replace((outbox.to_vec(), audit.clone()));
        Ok(RevocationOutcome {
            outbox_ids: outbox.iter().map(|o| o.id.clone()).collect(),
            audit_id: audit.id.clone(),
            affected_assets: affected,
        })
    }
}

fn flags(display: bool, analyze: bool) -> OperationFlags {
    OperationFlags {
        can_display: display,
        can_analyze_transiently: analyze,
        ..Default::default()
    }
}

fn base_store() -> (FakeStore, chrono::DateTime<Utc>) {
    let now = Utc::now();
    let sid = SourceId::parse("source-1").unwrap();
    let pid = PolicySnapshotId::parse("policy-1").unwrap();
    let p = SourcePolicy {
        id: pid.clone(),
        source_id: sid.clone(),
        version: "v1".into(),
        origin: OriginKind::AuthorizedExternal,
        status: PolicyStatus::Active,
        permissions: flags(true, false),
        expires_at: Some(now + Duration::days(1)),
        revoked_at: None,
    };
    let mut store = FakeStore::default();
    store
        .policies
        .lock()
        .unwrap()
        .insert(pid.as_str().to_string(), p);
    store.grants.lock().unwrap().push(Grant {
        id: di_domain::GrantId::parse("grant-1").unwrap(),
        subject_type: SubjectType::HumanUser,
        subject_id: "user-1".into(),
        capability: "*".into(),
        resource_scope: "*".into(),
        action: "*".into(),
        expires_at: None,
        revoked_at: None,
    });
    let root = AssetId::parse("asset-root").unwrap();
    let child = AssetId::parse("asset-child").unwrap();
    store.assets.lock().unwrap().insert(
        root.as_str().into(),
        AssetRightsRecord {
            asset_id: root.clone(),
            policy_snapshot_id: Some(pid),
            origin: OriginKind::AuthorizedExternal,
            policy_invalidated_at: None,
            retention_until: None,
        },
    );
    store.assets.lock().unwrap().insert(
        child.as_str().into(),
        AssetRightsRecord {
            asset_id: child.clone(),
            policy_snapshot_id: None,
            origin: OriginKind::UserOwned,
            policy_invalidated_at: None,
            retention_until: None,
        },
    );
    store
        .parents
        .lock()
        .unwrap()
        .insert(child.as_str().into(), vec![root]);
    (store, now)
}

#[test]
fn lineage_intersection_tests() {
    let (store, now) = base_store();
    let app = Application::new(store, Box::new(FixedClock(now)));
    let child = AssetId::parse("asset-child").unwrap();
    assert!(app
        .check_asset_access(
            SubjectType::HumanUser,
            "user-1",
            &child,
            Operation::Display,
            None
        )
        .is_ok());
    let err = app
        .check_asset_access(
            SubjectType::HumanUser,
            "user-1",
            &child,
            Operation::AnalyzeTransiently,
            None,
        )
        .unwrap_err();
    assert!(
        matches!(err, AppError::PolicyBlocked(ref code) if code == "POLICY_PERMISSION_NOT_GRANTED")
    );
}

#[test]
fn revocation_integration() {
    let (store, now) = base_store();
    let audits = store.audits.clone();
    let app = Application::new(store, Box::new(FixedClock(now)));
    let sid = SourceId::parse("source-1").unwrap();
    let outcome = app
        .revoke_source(SubjectType::HumanUser, "user-1", &sid, Some("req-1".into()))
        .unwrap();
    assert_eq!(outcome.affected_assets, 1);
    assert_eq!(outcome.outbox_ids.len(), 3);
    assert!(!audits.lock().unwrap().is_empty());
    let stored = app.store().revocation.lock().unwrap().clone().unwrap();
    assert_eq!(stored.0.len(), 3);
    assert!(stored
        .0
        .iter()
        .any(|o| o.event_type == "asset.purge_requested"));
    assert!(stored
        .0
        .iter()
        .any(|o| o.event_type == "derivative.invalidate_requested"));
    assert_eq!(stored.1.outcome, "succeeded");
    assert!(matches!(
        app.check_asset_access(
            SubjectType::HumanUser,
            "user-1",
            &AssetId::parse("asset-root").unwrap(),
            Operation::Display,
            None
        ),
        Err(AppError::PolicyBlocked(_))
    ));
}

#[test]
fn secret_redaction_test() {
    let value = serde_json::json!({
        "api_token": "plain",
        "nested": {"password": "hunter2", "authorization": "Bearer xyz", "ok": true},
        "note": "see https://user:pass@example.com and Bearer abc123 end",
        "arr": [{"cookie": "sid=1"}]
    });
    let redacted = redact_json(&value);
    let text = redacted.to_string();
    assert!(!text.contains("plain"));
    assert!(!text.contains("hunter2"));
    assert!(!text.contains("xyz"));
    assert!(!text.contains("user:pass"));
    assert!(!text.contains("abc123"));
    assert_eq!(redacted["api_token"], "[REDACTED]");
    assert_eq!(redacted["nested"]["ok"], true);
    assert_eq!(redacted["arr"][0]["cookie"], "[REDACTED]");
}
