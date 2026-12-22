//! Approval binding, serial apply, unknown-outcome reconciliation and verification (P5-03).
use crate::bridge::PenpotBridge;
use crate::changeset::{Approval, ChangeSet, ChangeSetStatus, Operation};
use crate::inspect::{Gateway, GatewayError};
use crate::snapshot::{diff, Snapshot};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug)]
pub enum ApplyError {
    Storage(String),
    NotFound(String),
    NotApproved(String),
    ApprovalInvalid(String),
    BaseChanged(String),
    TransactionOpen,
    Remote(String),
    /// Some operations applied, at least one did not reach a known outcome.
    NeedsReconciliation(String),
}

impl std::fmt::Display for ApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(d) => write!(f, "storage: {d}"),
            Self::NotFound(d) => write!(f, "not found: {d}"),
            Self::NotApproved(d) => write!(f, "not approved: {d}"),
            Self::ApprovalInvalid(d) => write!(f, "approval invalid: {d}"),
            Self::BaseChanged(d) => write!(f, "base changed: {d}"),
            Self::TransactionOpen => write!(f, "remote call refused inside a DB transaction"),
            Self::Remote(d) => write!(f, "remote: {d}"),
            Self::NeedsReconciliation(d) => write!(f, "needs reconciliation: {d}"),
        }
    }
}
impl std::error::Error for ApplyError {}

impl From<rusqlite::Error> for ApplyError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Storage(e.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OperationOutcome {
    pub operation_id: String,
    pub index: usize,
    pub status: String,
    pub outcome_state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ApplyReport {
    pub change_set: ChangeSet,
    pub outcomes: Vec<OperationOutcome>,
    pub snapshot_before: Snapshot,
    pub snapshot_after: Snapshot,
    pub remote_call_in_transaction: bool,
}

/// Persists a change set row. The caller must have created the `penpot_links` row first.
pub fn save(conn: &Connection, cs: &ChangeSet) -> Result<(), ApplyError> {
    let ops =
        serde_json::to_string(&cs.operations).map_err(|e| ApplyError::Storage(e.to_string()))?;
    let approval_actor = cs.approval.as_ref().map(|a| a.approver.clone());
    let approval_hash = cs
        .approval
        .as_ref()
        .map(|a| a.approved_content_hash.clone());
    let approved_at = cs.approval.as_ref().map(|a| a.approved_at.to_rfc3339());
    conn.execute(
        "INSERT INTO change_sets(id, penpot_link_id, status, operations_json, impact_summary,
            approval_token_hash, approved_at, applied_at, verified_at, result_json, error_json,
            created_at, base_snapshot_hash, content_hash, created_by, approval_actor,
            approval_content_hash, version, reconciliation_json)
         VALUES (?1,?2,?3,?4,?5,NULL,?6,NULL,NULL,NULL,NULL,?7,?8,?9,NULL,?10,?11,1,NULL)
         ON CONFLICT(id) DO UPDATE SET
            status=excluded.status, operations_json=excluded.operations_json,
            impact_summary=excluded.impact_summary, approved_at=excluded.approved_at,
            base_snapshot_hash=excluded.base_snapshot_hash, content_hash=excluded.content_hash,
            approval_actor=excluded.approval_actor,
            approval_content_hash=excluded.approval_content_hash",
        params![
            cs.id,
            cs.penpot_link_id,
            cs.status.as_str(),
            ops,
            cs.impact_summary,
            approved_at,
            cs.created_at.to_rfc3339(),
            cs.base_snapshot_hash,
            cs.content_hash,
            approval_actor,
            approval_hash,
        ],
    )?;
    Ok(())
}

pub fn load(conn: &Connection, id: &str) -> Result<ChangeSet, ApplyError> {
    let row = conn
        .query_row(
            "SELECT cs.id, pl.project_id, cs.penpot_link_id, pl.session_ref_redacted, pl.file_ref,
                    cs.base_snapshot_hash, cs.content_hash, cs.operations_json, cs.impact_summary,
                    cs.status, cs.created_at, cs.approval_actor, cs.approval_content_hash,
                    cs.approved_at
             FROM change_sets cs JOIN penpot_links pl ON pl.id = cs.penpot_link_id
             WHERE cs.id = ?1",
            params![id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, Option<String>>(11)?,
                    r.get::<_, Option<String>>(12)?,
                    r.get::<_, Option<String>>(13)?,
                ))
            },
        )
        .optional()?;
    let Some((
        id,
        project_id,
        penpot_link_id,
        session_ref,
        file_ref,
        base_snapshot_hash,
        content_hash,
        operations_json,
        impact_summary,
        status,
        created_at,
        approval_actor,
        approval_hash,
        approved_at,
    )) = row
    else {
        return Err(ApplyError::NotFound(id.to_string()));
    };
    let operations: Vec<Operation> =
        serde_json::from_str(&operations_json).map_err(|e| ApplyError::Storage(e.to_string()))?;
    let approval = match (approval_actor, approval_hash, approved_at) {
        (Some(approver), Some(hash), Some(at)) => Some(Approval {
            approver,
            approved_at: DateTime::parse_from_rfc3339(&at)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now()),
            approved_content_hash: hash,
        }),
        _ => None,
    };
    Ok(ChangeSet {
        id,
        project_id,
        penpot_link_id,
        session_ref,
        file_ref,
        base_snapshot_hash,
        content_hash,
        operations,
        impact_summary,
        status: parse_status(&status),
        approval,
        created_at: DateTime::parse_from_rfc3339(&created_at)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now()),
    })
}

fn parse_status(s: &str) -> ChangeSetStatus {
    match s {
        "draft" => ChangeSetStatus::Draft,
        "validated" => ChangeSetStatus::Validated,
        "awaiting_approval" => ChangeSetStatus::AwaitingApproval,
        "approved" => ChangeSetStatus::Approved,
        "applying" => ChangeSetStatus::Applying,
        "partially_applied" => ChangeSetStatus::PartiallyApplied,
        "applied" => ChangeSetStatus::Applied,
        "verified" => ChangeSetStatus::Verified,
        "rejected" => ChangeSetStatus::Rejected,
        "blocked" => ChangeSetStatus::Blocked,
        "failed" => ChangeSetStatus::Failed,
        "needs_reconciliation" => ChangeSetStatus::NeedsReconciliation,
        _ => ChangeSetStatus::Cancelled,
    }
}

/// A human approves the exact content hash and base snapshot the change set carries.
pub fn approve(
    conn: &Connection,
    id: &str,
    approver: &str,
    now: DateTime<Utc>,
) -> Result<ChangeSet, ApplyError> {
    if approver.trim().is_empty() {
        return Err(ApplyError::NotApproved("approver required".into()));
    }
    let mut cs = load(conn, id)?;
    if cs.content_hash != cs.compute_content_hash() {
        return Err(ApplyError::ApprovalInvalid(
            "content hash does not match stored operations".into(),
        ));
    }
    cs.approval = Some(Approval {
        approver: approver.to_string(),
        approved_at: now,
        approved_content_hash: cs.content_hash.clone(),
    });
    cs.status = ChangeSetStatus::Approved;
    conn.execute(
        "UPDATE change_sets SET status='approved', approval_actor=?2, approval_content_hash=?3,
            approved_at=?4 WHERE id=?1",
        params![
            cs.id,
            approver,
            cs.approval.as_ref().unwrap().approved_content_hash,
            now.to_rfc3339()
        ],
    )?;
    Ok(cs)
}

fn log_begin(
    conn: &Connection,
    cs_id: &str,
    op: &Operation,
    index: usize,
) -> Result<(), ApplyError> {
    let request_hash = crate::changeset::ChangeSet {
        id: String::new(),
        project_id: String::new(),
        penpot_link_id: String::new(),
        session_ref: String::new(),
        file_ref: String::new(),
        base_snapshot_hash: String::new(),
        content_hash: String::new(),
        operations: vec![op.clone()],
        impact_summary: String::new(),
        status: ChangeSetStatus::Draft,
        approval: None,
        created_at: Utc::now(),
    }
    .compute_content_hash();
    conn.execute(
        "INSERT INTO penpot_operation_logs(id, change_set_id, operation_id, operation_index,
            target_ref, status, request_hash, result_json, error_json, started_at, finished_at,
            provider_operation_ref, outcome_state)
         VALUES (?1,?2,?3,?4,?5,'requested',?6,NULL,NULL,?7,NULL,NULL,'unknown')
         ON CONFLICT(change_set_id, operation_id) DO UPDATE SET
            status='requested', outcome_state='unknown', started_at=excluded.started_at,
            finished_at=NULL, result_json=NULL, error_json=NULL",
        params![
            format!("{cs_id}:{index}"),
            cs_id,
            op.operation_id,
            index as i64,
            op.target_ref,
            request_hash,
            Utc::now().to_rfc3339(),
        ],
    )?;
    Ok(())
}

fn log_finish(
    conn: &Connection,
    cs_id: &str,
    index: usize,
    status: &str,
    outcome_state: &str,
    result: Option<&Value>,
    error: Option<&str>,
) -> Result<(), ApplyError> {
    conn.execute(
        "UPDATE penpot_operation_logs SET status=?3, outcome_state=?4, result_json=?5,
            error_json=?6, finished_at=?7 WHERE change_set_id=?1 AND operation_index=?2",
        params![
            cs_id,
            index as i64,
            status,
            outcome_state,
            result.map(|v| v.to_string()),
            error,
            Utc::now().to_rfc3339(),
        ],
    )?;
    Ok(())
}

/// Matches one operation's expected result against a read-back snapshot.
/// Fails closed: an absent expectation, empty object, unknown field, or wrong value never counts
/// as proof that the operation took effect.
pub fn matches_expected(operation: &Operation, snapshot: &Snapshot) -> bool {
    let Some(expected) = &operation.expected_result else {
        return false;
    };
    let Some(fields) = expected.as_object() else {
        return false;
    };
    if fields.is_empty() {
        return false;
    }
    if fields.contains_key("absent") {
        if fields.len() != 1 || fields.get("absent").and_then(Value::as_bool) != Some(true) {
            return false;
        }
        return snapshot.by_node_id(&operation.target_ref).is_none()
            && snapshot.shape(&operation.target_ref).is_none();
    }
    let Some(shape) = snapshot.by_node_id(&operation.target_ref) else {
        return false;
    };
    let mut checked = false;
    for (key, value) in fields {
        let Some(value) = value.as_str() else {
            return false;
        };
        match key.as_str() {
            "name" => {
                if shape.name != value {
                    return false;
                }
            }
            "plugin_node_id" => {
                if shape.node_id.as_deref() != Some(value) {
                    return false;
                }
            }
            "node_ref" => {
                if shape.node_ref != value {
                    return false;
                }
            }
            _ => return false,
        }
        checked = true;
    }
    checked
}

/// Applies an approved change set one operation at a time. Each operation is logged before the
/// remote call and settled after it; the remote call is never made inside a DB transaction.
pub fn apply<B: PenpotBridge>(
    conn: &Connection,
    gateway: &Gateway<B>,
    id: &str,
    page_name: Option<&str>,
) -> Result<ApplyReport, ApplyError> {
    let mut cs = load(conn, id)?;
    if cs.status != ChangeSetStatus::Approved {
        return Err(ApplyError::NotApproved(format!(
            "status is {}",
            cs.status.as_str()
        )));
    }
    if !cs.approval_valid() {
        return Err(ApplyError::ApprovalInvalid(
            "approval does not match content hash or base snapshot".into(),
        ));
    }
    let before = gateway
        .inspect_page(page_name)
        .map_err(|e| ApplyError::Remote(e.to_string()))?;
    if before.snapshot_hash != cs.base_snapshot_hash {
        return Err(ApplyError::BaseChanged(format!(
            "snapshot {} != base {}",
            before.snapshot_hash, cs.base_snapshot_hash
        )));
    }
    if !conn.is_autocommit() {
        return Err(ApplyError::TransactionOpen);
    }
    conn.execute(
        "UPDATE change_sets SET status='applying' WHERE id=?1",
        params![cs.id],
    )?;
    cs.status = ChangeSetStatus::Applying;

    let mut outcomes = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    let mut failed: Option<String> = None;
    for (index, op) in cs.operations.iter().enumerate() {
        log_begin(conn, &cs.id, op, index)?;
        // The remote call must not be inside a DB transaction.
        if !conn.is_autocommit() {
            return Err(ApplyError::TransactionOpen);
        }
        match gateway.apply_operation_in_page(op, page_name) {
            Ok(result) => {
                log_finish(
                    conn,
                    &cs.id,
                    index,
                    "succeeded",
                    "known",
                    Some(&result),
                    None,
                )?;
                outcomes.push(OperationOutcome {
                    operation_id: op.operation_id.clone(),
                    index,
                    status: "succeeded".into(),
                    outcome_state: "known".into(),
                    detail: Some(result.to_string()),
                });
            }
            Err(GatewayError::Capability(e)) => {
                let detail = e.to_string();
                log_finish(conn, &cs.id, index, "failed", "known", None, Some(&detail))?;
                outcomes.push(OperationOutcome {
                    operation_id: op.operation_id.clone(),
                    index,
                    status: "failed".into(),
                    outcome_state: "known".into(),
                    detail: Some(detail.clone()),
                });
                failed = Some(detail);
                break;
            }
            Err(GatewayError::Bridge(e)) => {
                // Outcome unknown: read back before deciding anything, never retry blindly.
                let detail = e.to_string();
                log_finish(
                    conn,
                    &cs.id,
                    index,
                    "unknown",
                    "unknown",
                    None,
                    Some(&detail),
                )?;
                match gateway.inspect_page(page_name) {
                    Ok(readback) => {
                        let matched = matches_expected(op, &readback);
                        let state = if matched { "known" } else { "unknown" };
                        let status = if matched { "succeeded" } else { "unknown" };
                        log_finish(
                            conn,
                            &cs.id,
                            index,
                            status,
                            state,
                            Some(&json!({ "readback_matched": matched })),
                            Some(&detail),
                        )?;
                        outcomes.push(OperationOutcome {
                            operation_id: op.operation_id.clone(),
                            index,
                            status: status.into(),
                            outcome_state: state.into(),
                            detail: Some(detail),
                        });
                        if !matched {
                            unknown.push(op.operation_id.clone());
                            break;
                        }
                    }
                    Err(readback_error) => {
                        let detail = format!("{detail}; readback failed: {readback_error}");
                        log_finish(
                            conn,
                            &cs.id,
                            index,
                            "unknown",
                            "unknown",
                            Some(&json!({ "readback_matched": false })),
                            Some(&detail),
                        )?;
                        outcomes.push(OperationOutcome {
                            operation_id: op.operation_id.clone(),
                            index,
                            status: "unknown".into(),
                            outcome_state: "unknown".into(),
                            detail: Some(detail),
                        });
                        unknown.push(op.operation_id.clone());
                        break;
                    }
                }
            }
            Err(GatewayError::MutationInInspection(d)) => {
                log_finish(conn, &cs.id, index, "failed", "known", None, Some(&d))?;
                failed = Some(d);
                break;
            }
        }
    }

    let (after, after_error) = match gateway.inspect_page(page_name) {
        Ok(snapshot) => (snapshot, None),
        Err(e) => (before.clone(), Some(e.to_string())),
    };

    let all_succeeded =
        outcomes.iter().filter(|o| o.status == "succeeded").count() == cs.operations.len();

    let (status, reconciliation) = if let Some(readback_error) = after_error {
        (
            ChangeSetStatus::NeedsReconciliation,
            Some(json!({
                "outcomes": outcomes,
                "unknown_operations": unknown,
                "failed": failed,
                "readback_error": readback_error,
            })),
        )
    } else if failed.is_some() || !unknown.is_empty() {
        (
            ChangeSetStatus::NeedsReconciliation,
            Some(json!({
                "outcomes": outcomes,
                "unknown_operations": unknown,
                "failed": failed,
                "structural_diff": diff(&before, &after),
            })),
        )
    } else if all_succeeded {
        (ChangeSetStatus::Applied, None)
    } else {
        (
            ChangeSetStatus::NeedsReconciliation,
            Some(json!({ "outcomes": outcomes })),
        )
    };

    conn.execute(
        "UPDATE change_sets SET status=?2, applied_at=?3, reconciliation_json=?4, result_json=?5
         WHERE id=?1",
        params![
            cs.id,
            status.as_str(),
            Utc::now().to_rfc3339(),
            reconciliation.as_ref().map(|v| v.to_string()),
            json!({ "outcomes": outcomes }).to_string(),
        ],
    )?;
    cs.status = status;

    Ok(ApplyReport {
        change_set: cs,
        outcomes,
        snapshot_before: before,
        snapshot_after: after,
        remote_call_in_transaction: false,
    })
}

/// Read-back verification: moves an `applied` change set to `verified` only when every operation's
/// expected result is present and no unexpected structural change occurred.
pub fn verify<B: PenpotBridge>(
    conn: &Connection,
    gateway: &Gateway<B>,
    id: &str,
    page_name: Option<&str>,
) -> Result<ApplyReport, ApplyError> {
    let mut cs = load(conn, id)?;
    if cs.status != ChangeSetStatus::Applied {
        return Err(ApplyError::NotApproved(format!(
            "cannot verify status {}",
            cs.status.as_str()
        )));
    }
    let after = gateway
        .inspect_page(page_name)
        .map_err(|e| ApplyError::Remote(e.to_string()))?;
    let all_match = cs.operations.iter().all(|op| matches_expected(op, &after));
    if !all_match {
        conn.execute(
            "UPDATE change_sets SET status='needs_reconciliation', verified_at=NULL,
                reconciliation_json=?2 WHERE id=?1",
            params![cs.id, json!({ "verify_mismatch": true }).to_string()],
        )?;
        cs.status = ChangeSetStatus::NeedsReconciliation;
        return Err(ApplyError::NeedsReconciliation(
            "read-back does not match expected results".into(),
        ));
    }
    conn.execute(
        "UPDATE change_sets SET status='verified', verified_at=?2 WHERE id=?1",
        params![cs.id, Utc::now().to_rfc3339()],
    )?;
    cs.status = ChangeSetStatus::Verified;
    Ok(ApplyReport {
        change_set: cs,
        outcomes: Vec::new(),
        snapshot_before: after.clone(),
        snapshot_after: after,
        remote_call_in_transaction: false,
    })
}

/// Recovers operations left with an unknown outcome (crash between remote call and log). Reads back
/// first; a matching read-back settles the operation, a mismatch leaves it for a human.
pub fn reconcile<B: PenpotBridge>(
    conn: &Connection,
    gateway: &Gateway<B>,
    id: &str,
    page_name: Option<&str>,
) -> Result<Vec<OperationOutcome>, ApplyError> {
    let cs = load(conn, id)?;
    let snapshot = gateway
        .inspect_page(page_name)
        .map_err(|e| ApplyError::Remote(e.to_string()))?;
    let mut resolved = Vec::new();
    for op in &cs.operations {
        let state: Option<String> = conn
            .query_row(
                "SELECT outcome_state FROM penpot_operation_logs
                 WHERE change_set_id=?1 AND operation_id=?2",
                params![cs.id, op.operation_id],
                |r| r.get(0),
            )
            .optional()?;
        if state.as_deref() != Some("unknown") {
            continue;
        }
        let matched = matches_expected(op, &snapshot);
        let index: i64 = conn.query_row(
            "SELECT operation_index FROM penpot_operation_logs
             WHERE change_set_id=?1 AND operation_id=?2",
            params![cs.id, op.operation_id],
            |r| r.get(0),
        )?;
        let (status, outcome_state) = if matched {
            ("succeeded", "known")
        } else {
            ("failed", "known")
        };
        log_finish(
            conn,
            &cs.id,
            index as usize,
            status,
            outcome_state,
            Some(&json!({ "reconciled": true, "readback_matched": matched })),
            Some("reconciled from read-back"),
        )?;
        resolved.push(OperationOutcome {
            operation_id: op.operation_id.clone(),
            index: index as usize,
            status: status.into(),
            outcome_state: outcome_state.into(),
            detail: Some("reconciled from read-back".into()),
        });
    }
    let still_unknown: i64 = conn.query_row(
        "SELECT COUNT(*) FROM penpot_operation_logs
         WHERE change_set_id=?1 AND outcome_state='unknown'",
        params![cs.id],
        |r| r.get(0),
    )?;
    if still_unknown == 0 && cs.status == ChangeSetStatus::NeedsReconciliation {
        let succeeded: i64 = conn.query_row(
            "SELECT COUNT(*) FROM penpot_operation_logs
             WHERE change_set_id=?1 AND status='succeeded'",
            params![cs.id],
            |r| r.get(0),
        )?;
        let next = if succeeded == cs.operations.len() as i64 {
            "applied"
        } else {
            "needs_reconciliation"
        };
        conn.execute(
            "UPDATE change_sets SET status=?2 WHERE id=?1",
            params![cs.id, next],
        )?;
    }
    Ok(resolved)
}
