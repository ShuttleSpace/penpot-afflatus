use chrono::{Duration, Utc};
use di_domain::{
    Operation, OperationFlags, OriginKind, PolicyDenial, PolicySnapshotId, PolicyStatus, SourceId,
    SourcePolicy,
};

fn id<T: std::str::FromStr>(s: &str) -> T
where
    T::Err: std::fmt::Debug,
{
    s.parse().unwrap()
}

fn flags(display: bool, analyze: bool, persist: bool) -> OperationFlags {
    OperationFlags {
        can_display: display,
        can_analyze_transiently: analyze,
        can_persist_binary: persist,
        ..Default::default()
    }
}

fn policy(now: chrono::DateTime<Utc>) -> SourcePolicy {
    SourcePolicy {
        id: id::<PolicySnapshotId>("policy-1"),
        source_id: id::<SourceId>("source-1"),
        version: "v1".into(),
        origin: OriginKind::AuthorizedExternal,
        status: PolicyStatus::Active,
        permissions: flags(true, false, false),
        expires_at: Some(now + Duration::days(1)),
        revoked_at: None,
    }
}

#[test]
fn policy_matrix_tests() {
    let now = Utc::now();
    let active = policy(now);
    assert!(active.evaluate(Operation::Display, now).is_ok());
    assert_eq!(
        active.evaluate(Operation::AnalyzeTransiently, now),
        Err(PolicyDenial::PermissionNotGranted)
    );

    let mut p = policy(now);
    p.origin = OriginKind::Unknown;
    assert_eq!(
        p.evaluate(Operation::Display, now),
        Err(PolicyDenial::UnknownOrigin)
    );
    let mut p = policy(now);
    p.status = PolicyStatus::PendingReview;
    assert_eq!(
        p.evaluate(Operation::Display, now),
        Err(PolicyDenial::PendingReview)
    );
    let mut p = policy(now);
    p.status = PolicyStatus::Revoked;
    assert_eq!(
        p.evaluate(Operation::Display, now),
        Err(PolicyDenial::Revoked)
    );
    let mut p = policy(now);
    p.status = PolicyStatus::Expired;
    assert_eq!(
        p.evaluate(Operation::Display, now),
        Err(PolicyDenial::Expired)
    );
    let mut p = policy(now);
    p.expires_at = Some(now - Duration::seconds(1));
    assert_eq!(
        p.evaluate(Operation::Display, now),
        Err(PolicyDenial::Expired)
    );

    let broad = flags(true, true, true);
    let narrow = flags(true, false, false);
    let intersection = OperationFlags::intersect_all(&[broad, narrow]);
    assert!(intersection.allow(Operation::Display));
    assert!(!intersection.allow(Operation::AnalyzeTransiently));
    assert!(!intersection.allow(Operation::PersistBinary));
    assert!(narrow.is_within(&broad));
    assert!(!broad.is_within(&narrow));
}
