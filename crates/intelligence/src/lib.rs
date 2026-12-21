//! Phase 3 research-board models: case comparison, evidence gaps and lock metadata.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaseSnapshot {
    pub case_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub fields: BTreeMap<String, serde_json::Value>,
    pub evidence_ids: Vec<String>,
    pub policy_snapshot_id: Option<String>,
}

impl CaseSnapshot {
    pub fn validate(&self) -> Result<(), String> {
        if self.case_id.trim().is_empty() || self.entity_id.trim().is_empty() {
            return Err("case_id and entity_id must be non-empty".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceGap {
    pub case_id: String,
    pub field: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaseComparison {
    pub common: BTreeMap<String, serde_json::Value>,
    pub differences: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
    pub counterexamples: Vec<String>,
    pub evidence_gaps: Vec<EvidenceGap>,
}

/// Deterministic compare of selected cases; missing fields and missing evidence are explicit gaps.
pub fn compare_cases(cases: &[CaseSnapshot]) -> Result<CaseComparison, String> {
    for case in cases {
        case.validate()?;
    }
    let mut common = BTreeMap::new();
    let mut differences: BTreeMap<String, BTreeMap<String, serde_json::Value>> = BTreeMap::new();
    let mut evidence_gaps = Vec::new();
    let mut keys = BTreeSet::new();
    for case in cases {
        if case.evidence_ids.is_empty() {
            evidence_gaps.push(EvidenceGap {
                case_id: case.case_id.clone(),
                field: None,
                reason: "no_evidence".into(),
            });
        }
        keys.extend(case.fields.keys().cloned());
    }
    for key in keys {
        let mut present = BTreeMap::new();
        for case in cases {
            match case.fields.get(&key) {
                Some(value) => {
                    present.insert(case.case_id.clone(), value.clone());
                }
                None => evidence_gaps.push(EvidenceGap {
                    case_id: case.case_id.clone(),
                    field: Some(key.clone()),
                    reason: "missing_field".into(),
                }),
            }
        }
        if present.len() == cases.len()
            && present
                .values()
                .all(|v| v == present.values().next().unwrap())
        {
            if let Some(value) = present.values().next() {
                common.insert(key, value.clone());
            }
        } else {
            differences.insert(key.clone(), present.clone());
        }
    }
    let mut counterexamples = Vec::new();
    if cases.len() >= 3 {
        for (key, values) in &differences {
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for value in values.values() {
                *counts.entry(value.to_string()).or_default() += 1;
            }
            if let Some((majority, _)) = counts.iter().max_by_key(|(_, count)| *count) {
                for (case_id, value) in values {
                    if value.to_string() != *majority {
                        counterexamples.push(format!("{case_id} differs on {key}"));
                    }
                }
            }
        }
    }
    counterexamples.sort();
    counterexamples.dedup();
    Ok(CaseComparison {
        common,
        differences,
        counterexamples,
        evidence_gaps,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReferenceLock {
    pub id: String,
    pub project_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub purpose: String,
    pub evidence_ids: Vec<String>,
    pub policy_snapshot_id: String,
    pub locked_by: String,
    pub locked_at: DateTime<Utc>,
}

impl ReferenceLock {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        project_id: impl Into<String>,
        entity_type: impl Into<String>,
        entity_id: impl Into<String>,
        purpose: impl Into<String>,
        policy_snapshot_id: impl Into<String>,
        locked_by: impl Into<String>,
        locked_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        let lock = Self {
            id: id.into(),
            project_id: project_id.into(),
            entity_type: entity_type.into(),
            entity_id: entity_id.into(),
            purpose: purpose.into(),
            evidence_ids: Vec::new(),
            policy_snapshot_id: policy_snapshot_id.into(),
            locked_by: locked_by.into(),
            locked_at,
        };
        if lock.id.trim().is_empty()
            || lock.project_id.trim().is_empty()
            || lock.entity_id.trim().is_empty()
            || lock.purpose.trim().is_empty()
            || lock.policy_snapshot_id.trim().is_empty()
            || lock.locked_by.trim().is_empty()
        {
            return Err(
                "reference lock requires id, project, entity, purpose, policy and actor".into(),
            );
        }
        Ok(lock)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResearchStatus {
    Planned,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl ResearchStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
    pub fn parse(value: &str) -> Result<Self, String> {
        Ok(match value {
            "planned" => Self::Planned,
            "running" => Self::Running,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => return Err(format!("unknown research status: {value}")),
        })
    }
}

/// A resumable research session: all state needed to continue lives in these fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResearchRun {
    pub id: String,
    pub project_id: String,
    pub query_plan: serde_json::Value,
    pub status: ResearchStatus,
    pub report_markdown: Option<String>,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

impl ResearchRun {
    pub fn new(
        id: impl Into<String>,
        project_id: impl Into<String>,
        query_plan: serde_json::Value,
        started_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        let run = Self {
            id: id.into(),
            project_id: project_id.into(),
            query_plan,
            status: ResearchStatus::Planned,
            report_markdown: None,
            started_at,
            finished_at: None,
        };
        if run.id.trim().is_empty() || run.project_id.trim().is_empty() {
            return Err("research run requires id and project".into());
        }
        Ok(run)
    }

    pub fn transition(&mut self, to: ResearchStatus, now: DateTime<Utc>) -> Result<(), String> {
        let allowed = matches!(
            (self.status, to),
            (
                ResearchStatus::Planned,
                ResearchStatus::Running | ResearchStatus::Cancelled
            ) | (
                ResearchStatus::Running,
                ResearchStatus::Paused
                    | ResearchStatus::Completed
                    | ResearchStatus::Failed
                    | ResearchStatus::Cancelled
            ) | (
                ResearchStatus::Paused,
                ResearchStatus::Running | ResearchStatus::Cancelled | ResearchStatus::Failed
            )
        );
        if !allowed {
            return Err(format!(
                "invalid research transition {} -> {}",
                self.status.as_str(),
                to.as_str()
            ));
        }
        self.status = to;
        if matches!(
            to,
            ResearchStatus::Completed | ResearchStatus::Failed | ResearchStatus::Cancelled
        ) {
            self.finished_at = Some(now);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResearchResult {
    pub id: String,
    pub run_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub title: String,
    pub evidence_ids: Vec<String>,
    pub confidence: f64,
    pub score_breakdown: serde_json::Value,
    pub payload: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl ResearchResult {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        run_id: impl Into<String>,
        entity_type: impl Into<String>,
        entity_id: impl Into<String>,
        title: impl Into<String>,
        evidence_ids: Vec<String>,
        confidence: f64,
        score_breakdown: serde_json::Value,
        payload: serde_json::Value,
        created_at: DateTime<Utc>,
    ) -> Result<Self, String> {
        let result = Self {
            id: id.into(),
            run_id: run_id.into(),
            entity_type: entity_type.into(),
            entity_id: entity_id.into(),
            title: title.into(),
            evidence_ids,
            confidence,
            score_breakdown,
            payload,
            created_at,
        };
        if result.id.trim().is_empty()
            || result.run_id.trim().is_empty()
            || result.entity_id.trim().is_empty()
            || result.title.trim().is_empty()
        {
            return Err("research result requires id, run, entity and title".into());
        }
        if !result.confidence.is_finite() || !(0.0..=1.0).contains(&result.confidence) {
            return Err("research result confidence must be 0..=1".into());
        }
        Ok(result)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReferenceExport {
    pub lock: ReferenceLock,
    pub exported_at: DateTime<Utc>,
}

mod direction;
pub use direction::*;
