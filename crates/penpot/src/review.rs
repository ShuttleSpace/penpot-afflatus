//! Review issue workflow, localized update scope and manual-edit conflict detection (P5-04).
use crate::changeset::{ChangeSet, ChangeSetStatus, Operation};
use crate::snapshot::Snapshot;
use chrono::{DateTime, Utc};
use di_design_ir::{DesignIrDocument, Node};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug)]
pub enum ReviewError {
    Storage(String),
    NotFound(String),
    Validation(String),
    EvidenceRequired(String),
    Conflict(String),
}

impl std::fmt::Display for ReviewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(d) => write!(f, "storage: {d}"),
            Self::NotFound(d) => write!(f, "not found: {d}"),
            Self::Validation(d) => write!(f, "validation: {d}"),
            Self::EvidenceRequired(d) => write!(f, "evidence required: {d}"),
            Self::Conflict(d) => write!(f, "conflict: {d}"),
        }
    }
}
impl std::error::Error for ReviewError {}
impl From<rusqlite::Error> for ReviewError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Storage(e.to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReviewIssue {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub original_feedback: String,
    #[serde(default)]
    pub agent_interpretation: Option<String>,
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
    pub status: String,
    #[serde(default)]
    pub penpot_page_ref: Option<String>,
    #[serde(default)]
    pub penpot_node_ref: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub fn create_issue(conn: &Connection, issue: &ReviewIssue) -> Result<(), ReviewError> {
    if issue.id.trim().is_empty() || issue.title.trim().is_empty() {
        return Err(ReviewError::Validation("id and title required".into()));
    }
    conn.execute(
        "INSERT INTO review_issues(id, project_id, title, original_feedback, agent_interpretation,
            acceptance_criteria_json, status, penpot_page_ref, penpot_node_ref, created_at, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![
            issue.id,
            issue.project_id,
            issue.title,
            issue.original_feedback,
            issue.agent_interpretation,
            serde_json::to_string(&issue.acceptance_criteria).unwrap_or_else(|_| "[]".into()),
            issue.status,
            issue.penpot_page_ref,
            issue.penpot_node_ref,
            issue.created_at.to_rfc3339(),
            issue.updated_at.to_rfc3339(),
        ],
    )?;
    record_event(
        conn,
        &issue.id,
        "created",
        json!({ "title": issue.title }),
        issue.created_at,
    )
}

pub fn load_issue(conn: &Connection, id: &str) -> Result<ReviewIssue, ReviewError> {
    conn.query_row(
        "SELECT id, project_id, title, original_feedback, agent_interpretation,
                acceptance_criteria_json, status, penpot_page_ref, penpot_node_ref,
                created_at, updated_at
         FROM review_issues WHERE id = ?1",
        params![id],
        |r| {
            let criteria: String = r.get(5)?;
            Ok(ReviewIssue {
                id: r.get(0)?,
                project_id: r.get(1)?,
                title: r.get(2)?,
                original_feedback: r.get(3)?,
                agent_interpretation: r.get(4)?,
                acceptance_criteria: serde_json::from_str(&criteria).unwrap_or_default(),
                status: r.get(6)?,
                penpot_page_ref: r.get(7)?,
                penpot_node_ref: r.get(8)?,
                created_at: DateTime::parse_from_rfc3339(&r.get::<_, String>(9)?)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&r.get::<_, String>(10)?)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        },
    )
    .optional()?
    .ok_or_else(|| ReviewError::NotFound(id.to_string()))
}

pub fn record_event(
    conn: &Connection,
    issue_id: &str,
    event_type: &str,
    payload: Value,
    now: DateTime<Utc>,
) -> Result<(), ReviewError> {
    let event_id = format!(
        "evt-{}-{}",
        issue_id,
        now.timestamp_nanos_opt().unwrap_or(0)
    );
    conn.execute(
        "INSERT INTO review_events(id, review_issue_id, event_type, payload_json, created_at)
         VALUES (?1,?2,?3,?4,?5)",
        params![
            event_id,
            issue_id,
            event_type,
            payload.to_string(),
            now.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn set_interpretation(
    conn: &Connection,
    id: &str,
    interpretation: &str,
    now: DateTime<Utc>,
) -> Result<ReviewIssue, ReviewError> {
    if interpretation.trim().is_empty() {
        return Err(ReviewError::Validation("interpretation required".into()));
    }
    let mut issue = load_issue(conn, id)?;
    conn.execute(
        "UPDATE review_issues SET agent_interpretation=?2, status='in_review', updated_at=?3
         WHERE id=?1",
        params![id, interpretation, now.to_rfc3339()],
    )?;
    issue.agent_interpretation = Some(interpretation.to_string());
    issue.status = "in_review".into();
    issue.updated_at = now;
    record_event(
        conn,
        id,
        "interpreted",
        json!({ "interpretation": interpretation }),
        now,
    )?;
    Ok(issue)
}

fn reference_is_verified(conn: &Connection, reference: &str) -> Result<bool, ReviewError> {
    let evidence: Option<String> = conn
        .query_row(
            "SELECT verification_status FROM evidence WHERE id = ?1",
            params![reference],
            |r| r.get(0),
        )
        .optional()?;
    if evidence.as_deref() == Some("verified") {
        return Ok(true);
    }
    let change_set: Option<String> = conn
        .query_row(
            "SELECT status FROM change_sets WHERE id = ?1",
            params![reference],
            |r| r.get(0),
        )
        .optional()?;
    Ok(change_set.as_deref() == Some("verified"))
}

/// Closing an issue requires at least one verified evidence or change-set reference.
pub fn close_issue(
    conn: &Connection,
    id: &str,
    evidence_refs: &[String],
    now: DateTime<Utc>,
) -> Result<ReviewIssue, ReviewError> {
    let mut issue = load_issue(conn, id)?;
    if evidence_refs.is_empty() {
        return Err(ReviewError::EvidenceRequired(
            "closing requires verification evidence".into(),
        ));
    }
    for reference in evidence_refs {
        if !reference_is_verified(conn, reference)? {
            return Err(ReviewError::EvidenceRequired(format!(
                "reference {reference} is not verified"
            )));
        }
    }
    conn.execute(
        "UPDATE review_issues SET status='closed', updated_at=?2 WHERE id=?1",
        params![id, now.to_rfc3339()],
    )?;
    issue.status = "closed".into();
    issue.updated_at = now;
    record_event(
        conn,
        id,
        "closed",
        json!({ "evidence_refs": evidence_refs }),
        now,
    )?;
    Ok(issue)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SideEffect {
    pub node_id: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct LocalizedUpdate {
    pub change_set: ChangeSet,
    pub excluded: Vec<String>,
    pub side_effects: Vec<SideEffect>,
}

fn collect_nodes<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    out.push(node);
    for child in &node.children {
        collect_nodes(child, out);
    }
}

/// Keeps only operations targeting the selected nodes. Operations outside the selection are
/// reported as excluded; siblings of selected nodes are reported as layout side effects.
pub fn localize(
    change_set: &ChangeSet,
    selection: &[String],
    ir: &DesignIrDocument,
) -> LocalizedUpdate {
    let selected: Vec<&Node> = {
        let mut all = Vec::new();
        for page in &ir.pages {
            collect_nodes(&page.root, &mut all);
        }
        all.into_iter()
            .filter(|n| selection.iter().any(|s| s == &n.node_id))
            .collect()
    };
    let selected_ids: Vec<&str> = selected.iter().map(|n| n.node_id.as_str()).collect();

    let mut kept = Vec::new();
    let mut excluded = Vec::new();
    for op in &change_set.operations {
        if selected_ids.contains(&op.target_ref.as_str()) {
            kept.push(op.clone());
        } else {
            excluded.push(op.target_ref.clone());
        }
    }

    // Siblings under the same parent can shift when a selected node's geometry changes.
    let mut parent_of: Vec<(&str, &Node)> = Vec::new();
    for page in &ir.pages {
        let mut all = Vec::new();
        collect_nodes(&page.root, &mut all);
        for node in all {
            for child in &node.children {
                parent_of.push((child.node_id.as_str(), node));
            }
        }
    }
    let mut side_effects = Vec::new();
    for node in &selected {
        if let Some((_, parent)) = parent_of.iter().find(|(id, _)| *id == node.node_id) {
            for sibling in &parent.children {
                if sibling.node_id != node.node_id
                    && !selected_ids.contains(&sibling.node_id.as_str())
                {
                    side_effects.push(SideEffect {
                        node_id: sibling.node_id.clone(),
                        reason: format!("sibling of {} under {}", node.node_id, parent.node_id),
                    });
                }
            }
        }
    }
    side_effects.sort_by(|a, b| a.node_id.cmp(&b.node_id));
    side_effects.dedup_by(|a, b| a.node_id == b.node_id);

    let mut scoped = change_set.clone();
    scoped.operations = kept;
    scoped.approval = None;
    scoped.status = ChangeSetStatus::Draft;
    scoped = scoped.recompute();
    LocalizedUpdate {
        change_set: scoped,
        excluded,
        side_effects,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conflict {
    pub operation_id: String,
    pub node_ref: String,
    pub kind: String,
    pub detail: String,
    pub requires_human: bool,
}

/// Compares each update operation's anchored snapshot with the live snapshot. A changed or
/// deleted node is a manual-edit conflict that a human must resolve before applying.
pub fn detect_conflicts(
    operations: &[Operation],
    anchored: &Snapshot,
    current: &Snapshot,
) -> Vec<Conflict> {
    let mut conflicts = Vec::new();
    for op in operations {
        if op.op_type != "update_node" {
            continue;
        }
        let anchored_hash = anchored.node_hash(&op.target_ref);
        let current_hash = current.node_hash(&op.target_ref);
        if current_hash.is_none() {
            conflicts.push(Conflict {
                operation_id: op.operation_id.clone(),
                node_ref: op.target_ref.clone(),
                kind: "deleted_remotely".into(),
                detail: format!(
                    "node {} no longer exists in the live snapshot",
                    op.target_ref
                ),
                requires_human: true,
            });
            continue;
        }
        if anchored_hash != current_hash {
            conflicts.push(Conflict {
                operation_id: op.operation_id.clone(),
                node_ref: op.target_ref.clone(),
                kind: "manual_edit".into(),
                detail: format!(
                    "node {} changed since the anchored snapshot ({} -> {})",
                    op.target_ref,
                    anchored_hash.unwrap_or_default(),
                    current_hash.unwrap_or_default()
                ),
                requires_human: true,
            });
            continue;
        }
        if let Some(expected) = op
            .precondition
            .as_ref()
            .and_then(|p| p.get("expected_node_hash"))
            .and_then(|v| v.as_str())
        {
            if current_hash.as_deref() != Some(expected) {
                conflicts.push(Conflict {
                    operation_id: op.operation_id.clone(),
                    node_ref: op.target_ref.clone(),
                    kind: "precondition_mismatch".into(),
                    detail: format!("expected hash {expected} does not match live node"),
                    requires_human: true,
                });
            }
        }
    }
    conflicts
}

/// A human acknowledges conflicts by node ref; acknowledged conflicts no longer require human
/// action. Returns the number of remaining unresolved conflicts.
pub fn acknowledge_conflicts(conflicts: &mut [Conflict], acknowledged_nodes: &[String]) -> usize {
    for conflict in conflicts.iter_mut() {
        if acknowledged_nodes.iter().any(|n| n == &conflict.node_ref) {
            conflict.requires_human = false;
        }
    }
    conflicts.iter().filter(|c| c.requires_human).count()
}
