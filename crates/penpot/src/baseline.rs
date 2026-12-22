//! Baseline freeze: uniqueness, snapshot hash binding and rights revalidation (P5-05).
use chrono::{DateTime, Utc};
use di_design_ir::{canonical_string, IrStore};
use di_domain::{Operation, SourcePolicy};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub enum BaselineError {
    Storage(String),
    NotFound(String),
    HashMismatch(String),
    NotNewer(String),
    RightsDenied(String),
    Duplicate(String),
    ProjectMismatch,
}

impl std::fmt::Display for BaselineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(d) => write!(f, "storage: {d}"),
            Self::NotFound(d) => write!(f, "not found: {d}"),
            Self::HashMismatch(d) => write!(f, "hash mismatch: {d}"),
            Self::NotNewer(d) => write!(f, "not newer: {d}"),
            Self::RightsDenied(d) => write!(f, "rights denied: {d}"),
            Self::Duplicate(d) => write!(f, "duplicate: {d}"),
            Self::ProjectMismatch => write!(f, "IR document belongs to another project"),
        }
    }
}
impl std::error::Error for BaselineError {}
impl From<rusqlite::Error> for BaselineError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Storage(e.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct FreezeRequest {
    pub baseline_id: String,
    pub project_id: String,
    pub ir_document_id: String,
    pub penpot_link_id: Option<String>,
    pub penpot_snapshot_hash: String,
    pub observed_snapshot_hash: String,
    pub approved_by: String,
    pub decision_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub policies: Vec<SourcePolicy>,
    pub frozen_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BaselineRecord {
    pub baseline_id: String,
    pub project_id: String,
    pub ir_document_id: String,
    pub ir_hash: String,
    pub penpot_snapshot_hash: String,
    pub freeze_hash: String,
    pub decision_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub ir_version: i64,
    pub status: String,
}

fn freeze_hash(
    ir_hash: &str,
    snapshot_hash: &str,
    decision_refs: &[String],
    evidence_refs: &[String],
) -> String {
    let body = json!({
        "ir_hash": ir_hash,
        "penpot_snapshot_hash": snapshot_hash,
        "decision_refs": decision_refs,
        "evidence_refs": evidence_refs,
    });
    let canonical = canonical_string(&body).unwrap_or_else(|_| body.to_string());
    let mut h = Sha256::new();
    h.update(canonical.as_bytes());
    format!("{:x}", h.finalize())
}

pub fn freeze(conn: &Connection, req: &FreezeRequest) -> Result<BaselineRecord, BaselineError> {
    if req.penpot_snapshot_hash != req.observed_snapshot_hash {
        return Err(BaselineError::HashMismatch(format!(
            "frozen {} != observed {}",
            req.penpot_snapshot_hash, req.observed_snapshot_hash
        )));
    }
    let (ir_hash, ir_version, ir_project): (String, i64, String) = conn
        .query_row(
            "SELECT content_hash, version, project_id FROM design_ir_documents WHERE id = ?1",
            params![req.ir_document_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| BaselineError::NotFound(req.ir_document_id.clone()))?;
    if ir_project != req.project_id {
        return Err(BaselineError::ProjectMismatch);
    }
    // The frozen IR must be the latest version for the project.
    let latest: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM design_ir_documents WHERE project_id = ?1",
        params![req.project_id],
        |r| r.get(0),
    )?;
    if ir_version < latest {
        return Err(BaselineError::NotNewer(format!(
            "IR version {ir_version} is not the latest {latest}"
        )));
    }
    // One active baseline; freezing the same IR twice is refused, older IR versions are refused.
    if let Some((prior_ir, prior_version)) = conn
        .query_row(
            "SELECT b.design_ir_document_id, d.version
             FROM design_baselines b JOIN design_ir_documents d ON d.id = b.design_ir_document_id
             WHERE b.project_id = ?1 AND b.status = 'active'",
            params![req.project_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )
        .optional()?
    {
        if prior_ir == req.ir_document_id {
            return Err(BaselineError::Duplicate(format!(
                "baseline already frozen for {}",
                req.ir_document_id
            )));
        }
        if ir_version <= prior_version {
            return Err(BaselineError::NotNewer(format!(
                "IR version {ir_version} is not newer than frozen {prior_version}"
            )));
        }
    }
    // Rights revalidation at freeze time: a revoked or expired policy blocks the freeze.
    for policy in &req.policies {
        policy
            .evaluate(Operation::StoreMetadata, req.frozen_at)
            .map_err(|denial| {
                BaselineError::RightsDenied(format!("{}: {}", policy.id, denial.code()))
            })?;
    }
    let hash = freeze_hash(
        &ir_hash,
        &req.penpot_snapshot_hash,
        &req.decision_refs,
        &req.evidence_refs,
    );
    IrStore::new(conn)
        .record_baseline(
            &req.baseline_id,
            &req.project_id,
            &req.ir_document_id,
            req.penpot_link_id.as_deref(),
            Some(&req.penpot_snapshot_hash),
            &req.approved_by,
            req.frozen_at,
        )
        .map_err(|e| BaselineError::Storage(e.to_string()))?;
    conn.execute(
        "INSERT INTO audit_events(id, actor_type, actor_id, action, resource_type, resource_id,
            outcome, reason_code, request_id, payload_redacted_json, created_at)
         VALUES (?1,'human_user',?2,'baseline.freeze','design_baseline',?3,'succeeded',NULL,NULL,?4,?5)",
        params![
            format!("audit-{}", req.baseline_id),
            req.approved_by,
            req.baseline_id,
            json!({
                "ir_document_id": req.ir_document_id,
                "ir_hash": ir_hash,
                "penpot_snapshot_hash": req.penpot_snapshot_hash,
                "decision_refs": req.decision_refs,
                "evidence_refs": req.evidence_refs,
                "freeze_hash": hash,
            })
            .to_string(),
            req.frozen_at.to_rfc3339(),
        ],
    )?;
    Ok(BaselineRecord {
        baseline_id: req.baseline_id.clone(),
        project_id: req.project_id.clone(),
        ir_document_id: req.ir_document_id.clone(),
        ir_hash,
        penpot_snapshot_hash: req.penpot_snapshot_hash.clone(),
        freeze_hash: hash,
        decision_refs: req.decision_refs.clone(),
        evidence_refs: req.evidence_refs.clone(),
        ir_version,
        status: "active".into(),
    })
}

pub fn baselines(
    conn: &Connection,
    project_id: &str,
) -> Result<Vec<(String, String, String)>, BaselineError> {
    let mut stmt = conn.prepare(
        "SELECT id, design_ir_document_id, status FROM design_baselines
         WHERE project_id = ?1 ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map(params![project_id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}
