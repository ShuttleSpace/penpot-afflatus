//! Phase 4 direction proposals: provenance, approval boundary and case-language mixing guard.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectionStatus {
    Proposed,
    Approved,
    Superseded,
}

impl DirectionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Approved => "approved",
            Self::Superseded => "superseded",
        }
    }
    pub fn parse(value: &str) -> Result<Self, String> {
        Ok(match value {
            "proposed" => Self::Proposed,
            "approved" => Self::Approved,
            "superseded" => Self::Superseded,
            _ => return Err(format!("unknown direction status: {value}")),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inference {
    pub inference_id: String,
    pub statement: String,
    pub confidence: f64,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    pub gap_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DirectionDecision {
    pub decision_id: String,
    pub statement: String,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    pub evidence_gap_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceCaseLanguage {
    pub case_id: String,
    pub visual_language: String,
}

/// A structured proposal. Facts, assumptions, inferences and decisions are separate vectors and
/// never share an entry; decisions must cite evidence or explicitly record an evidence gap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DirectionProposal {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub visual_language: String,
    pub facts: Vec<String>,
    pub assumptions: Vec<String>,
    pub inferences: Vec<Inference>,
    pub decisions: Vec<DirectionDecision>,
    pub reference_cases: Vec<ReferenceCaseLanguage>,
    pub mix_reason: Option<String>,
    pub status: DirectionStatus,
    pub version: u32,
    pub proposed_by: String,
    pub approved_by: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl DirectionProposal {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        project_id: impl Into<String>,
        title: impl Into<String>,
        visual_language: impl Into<String>,
        facts: Vec<String>,
        assumptions: Vec<String>,
        inferences: Vec<Inference>,
        decisions: Vec<DirectionDecision>,
        reference_cases: Vec<ReferenceCaseLanguage>,
        mix_reason: Option<String>,
        proposed_by: impl Into<String>,
        version: u32,
        now: DateTime<Utc>,
    ) -> Result<Self, String> {
        let proposal = Self {
            id: id.into(),
            project_id: project_id.into(),
            title: title.into(),
            visual_language: visual_language.into(),
            facts,
            assumptions,
            inferences,
            decisions,
            reference_cases,
            mix_reason,
            status: DirectionStatus::Proposed,
            version,
            proposed_by: proposed_by.into(),
            approved_by: None,
            approved_at: None,
            created_at: now,
        };
        proposal.validate()?;
        Ok(proposal)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty()
            || self.project_id.trim().is_empty()
            || self.title.trim().is_empty()
            || self.visual_language.trim().is_empty()
            || self.proposed_by.trim().is_empty()
        {
            return Err("direction requires id, project, title, language and proposer".into());
        }
        if self.version == 0 {
            return Err("direction version must be positive".into());
        }
        let mut seen_text = HashSet::new();
        for (category, item) in self
            .facts
            .iter()
            .map(|s| ("facts", s))
            .chain(self.assumptions.iter().map(|s| ("assumptions", s)))
        {
            if item.trim().is_empty() || item.trim() != item {
                return Err(format!("{category} entry must be non-empty and trimmed"));
            }
            if !seen_text.insert(item.to_lowercase()) {
                return Err(format!(
                    "entry appears in more than one category or twice: {item}"
                ));
            }
        }
        let mut inference_ids = HashSet::new();
        for inference in &self.inferences {
            if inference.inference_id.trim().is_empty()
                || !inference_ids.insert(inference.inference_id.as_str())
            {
                return Err("inference id must be unique and non-empty".into());
            }
            if inference.statement.trim().is_empty()
                || inference.statement.trim() != inference.statement
            {
                return Err("inference statement must be non-empty and trimmed".into());
            }
            if !(inference.confidence.is_finite() && (0.0..=1.0).contains(&inference.confidence)) {
                return Err("inference confidence must be finite and in 0..=1".into());
            }
            if !seen_text.insert(inference.statement.to_lowercase()) {
                return Err(format!(
                    "inference duplicates a fact/assumption or another inference: {}",
                    inference.statement
                ));
            }
            if inference.evidence_refs.is_empty()
                && inference
                    .gap_reason
                    .as_deref()
                    .map(|r| r.trim().is_empty())
                    .unwrap_or(true)
            {
                return Err(format!(
                    "inference {} must cite evidence or a gap reason",
                    inference.inference_id
                ));
            }
        }
        let mut decision_ids = HashSet::new();
        for decision in &self.decisions {
            if decision.decision_id.trim().is_empty()
                || !decision_ids.insert(decision.decision_id.as_str())
            {
                return Err("decision id must be unique and non-empty".into());
            }
            if decision.statement.trim().is_empty()
                || decision.statement.trim() != decision.statement
            {
                return Err("decision statement must be non-empty and trimmed".into());
            }
            if !seen_text.insert(decision.statement.to_lowercase()) {
                return Err(format!(
                    "decision duplicates another category entry or decision: {}",
                    decision.statement
                ));
            }
            let has_evidence = !decision.evidence_refs.is_empty()
                && decision
                    .evidence_refs
                    .iter()
                    .all(|e| !e.trim().is_empty());
            let has_gap = decision
                .evidence_gap_reason
                .as_deref()
                .map(|r| !r.trim().is_empty())
                .unwrap_or(false);
            if !has_evidence && !has_gap {
                return Err(format!(
                    "decision {} must cite evidence or record an evidence gap reason",
                    decision.decision_id
                ));
            }
        }
        let mut languages = HashSet::new();
        for case in &self.reference_cases {
            if case.case_id.trim().is_empty() || case.visual_language.trim().is_empty() {
                return Err("reference case requires id and visual language".into());
            }
            languages.insert(case.visual_language.to_lowercase());
        }
        let has_reason = self
            .mix_reason
            .as_deref()
            .map(|r| !r.trim().is_empty())
            .unwrap_or(false);
        if languages.len() > 1 && !has_reason {
            return Err("multiple case visual languages require a mix_reason".into());
        }
        Ok(())
    }

    pub fn mark_approved(
        &mut self,
        approved_by: impl Into<String>,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        if self.status != DirectionStatus::Proposed {
            return Err("only a proposed direction can be approved".into());
        }
        let actor = approved_by.into();
        if actor.trim().is_empty() {
            return Err("approved_by is required".into());
        }
        self.status = DirectionStatus::Approved;
        self.approved_by = Some(actor);
        self.approved_at = Some(now);
        Ok(())
    }

    pub fn mark_superseded(&mut self) -> Result<(), String> {
        if self.status == DirectionStatus::Superseded {
            return Err("direction is already superseded".into());
        }
        self.status = DirectionStatus::Superseded;
        Ok(())
    }
}
