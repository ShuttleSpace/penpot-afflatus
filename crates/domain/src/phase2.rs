//! Phase 2 project, brief, curated reference and verification domain types.
use crate::{DomainError, ProjectId, SubjectType};
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectStatus {
    Draft,
    Active,
    Archived,
}

impl ProjectStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Active => "active",
            Self::Archived => "archived",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Ok(match value {
            "draft" => Self::Draft,
            "active" => Self::Active,
            "archived" => Self::Archived,
            _ => return Err(DomainError::InvalidValue(value.to_string())),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub status: ProjectStatus,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub archived_at: Option<DateTime<Utc>>,
}

impl Project {
    pub fn new(
        id: ProjectId,
        name: impl Into<String>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let name = name.into();
        validate_name(&name)?;
        Ok(Self {
            id,
            name,
            status: ProjectStatus::Draft,
            version: 1,
            created_at: now,
            updated_at: now,
            archived_at: None,
        })
    }
}

pub fn validate_name(name: &str) -> Result<(), DomainError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 || trimmed != name {
        return Err(DomainError::InvalidValue(
            "project name must be 1..=200 non-padded characters".into(),
        ));
    }
    Ok(())
}

/// Design brief keeps facts, assumptions and unknowns in three distinct, non-overlapping sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignBrief {
    pub project_id: ProjectId,
    pub facts: Vec<String>,
    pub assumptions: Vec<String>,
    pub unknowns: Vec<String>,
    pub version: u32,
    pub updated_by: String,
    pub updated_at: DateTime<Utc>,
}

impl DesignBrief {
    pub fn new(
        project_id: ProjectId,
        facts: Vec<String>,
        assumptions: Vec<String>,
        unknowns: Vec<String>,
        updated_by: impl Into<String>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let brief = Self {
            project_id,
            facts,
            assumptions,
            unknowns,
            version: 1,
            updated_by: updated_by.into(),
            updated_at: now,
        };
        brief.validate()?;
        Ok(brief)
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        let mut all = HashSet::new();
        for (category, items) in [
            ("facts", &self.facts),
            ("assumptions", &self.assumptions),
            ("unknowns", &self.unknowns),
        ] {
            for item in items {
                let trimmed = item.trim();
                if trimmed.is_empty() || trimmed != item {
                    return Err(DomainError::InvalidValue(format!(
                        "{category} entries must be non-empty and trimmed"
                    )));
                }
                if !all.insert(item.to_ascii_lowercase()) {
                    return Err(DomainError::InvalidValue(format!(
                        "brief entry appears in more than one category or twice: {item}"
                    )));
                }
            }
        }
        if self.updated_by.trim().is_empty() {
            return Err(DomainError::InvalidValue(
                "brief updated_by is required".into(),
            ));
        }
        Ok(())
    }

    pub fn next_version(
        &self,
        facts: Vec<String>,
        assumptions: Vec<String>,
        unknowns: Vec<String>,
        updated_by: impl Into<String>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let next = Self {
            project_id: self.project_id.clone(),
            facts,
            assumptions,
            unknowns,
            version: self
                .version
                .checked_add(1)
                .ok_or_else(|| DomainError::InvalidValue("brief version overflow".into()))?,
            updated_by: updated_by.into(),
            updated_at: now,
        };
        next.validate()?;
        Ok(next)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    App,
    Screen,
    Flow,
    Pattern,
    Style,
    Asset,
}

impl EntityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Screen => "screen",
            Self::Flow => "flow",
            Self::Pattern => "pattern",
            Self::Style => "style",
            Self::Asset => "asset",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Ok(match value {
            "app" => Self::App,
            "screen" => Self::Screen,
            "flow" => Self::Flow,
            "pattern" => Self::Pattern,
            "style" => Self::Style,
            "asset" => Self::Asset,
            _ => return Err(DomainError::InvalidValue(value.to_string())),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationStatus {
    MachineExtracted,
    Unverified,
    Verified,
    Rejected,
}

impl VerificationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MachineExtracted => "machine_extracted",
            Self::Unverified => "unverified",
            Self::Verified => "verified",
            Self::Rejected => "rejected",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Ok(match value {
            "machine_extracted" => Self::MachineExtracted,
            "unverified" => Self::Unverified,
            "verified" => Self::Verified,
            "rejected" => Self::Rejected,
            _ => return Err(DomainError::InvalidValue(value.to_string())),
        })
    }
}

/// Human-confirmed fields are stored apart from machine observations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedFields {
    pub title: String,
    pub tags: Vec<String>,
    pub fields: BTreeMap<String, String>,
    pub actor_type: SubjectType,
    pub actor_id: String,
    pub confirmed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceRecord {
    pub entity_id: String,
    pub kind: EntityKind,
    /// Machine observation is immutable data owned by the extraction pipeline.
    pub machine_observation: serde_json::Value,
    pub confidence: f64,
    pub verification_status: VerificationStatus,
    pub confirmed: Option<ConfirmedFields>,
    pub version: u32,
    pub updated_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl ReferenceRecord {
    pub fn from_machine(
        entity_id: impl Into<String>,
        kind: EntityKind,
        machine_observation: serde_json::Value,
        confidence: f64,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let entity_id = entity_id.into();
        if entity_id.trim().is_empty() {
            return Err(DomainError::InvalidValue("entity id is required".into()));
        }
        validate_confidence(confidence)?;
        Ok(Self {
            entity_id,
            kind,
            machine_observation,
            confidence,
            verification_status: VerificationStatus::MachineExtracted,
            confirmed: None,
            version: 1,
            updated_by: "machine".into(),
            created_at: now,
            updated_at: now,
            deleted_at: None,
        })
    }

    /// Machine updates may refresh the observation and confidence but can never verify.
    pub fn apply_machine_observation(
        &mut self,
        observation: serde_json::Value,
        confidence: f64,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        validate_confidence(confidence)?;
        self.machine_observation = observation;
        self.confidence = confidence;
        if self.verification_status == VerificationStatus::MachineExtracted {
            self.verification_status = VerificationStatus::MachineExtracted;
        }
        self.updated_by = "machine".into();
        self.updated_at = now;
        Ok(())
    }

    pub fn confirm(
        &mut self,
        actor_type: SubjectType,
        actor_id: impl Into<String>,
        title: impl Into<String>,
        tags: Vec<String>,
        fields: BTreeMap<String, String>,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if actor_type != SubjectType::HumanUser {
            return Err(DomainError::InvalidValue(
                "only an explicit human user may verify a reference".into(),
            ));
        }
        let actor_id = actor_id.into();
        if actor_id.trim().is_empty() {
            return Err(DomainError::InvalidValue(
                "verification actor id is required".into(),
            ));
        }
        let title = title.into();
        if title.trim().is_empty() {
            return Err(DomainError::InvalidValue(
                "confirmed title is required".into(),
            ));
        }
        let confirmed = ConfirmedFields {
            title,
            tags,
            fields,
            actor_type,
            actor_id: actor_id.clone(),
            confirmed_at: now,
        };
        self.confirmed = Some(confirmed);
        self.verification_status = VerificationStatus::Verified;
        bump_version(self, actor_id, now)?;
        Ok(())
    }

    pub fn reject_human(
        &mut self,
        actor_type: SubjectType,
        actor_id: impl Into<String>,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if actor_type != SubjectType::HumanUser {
            return Err(DomainError::InvalidValue(
                "only a human user may reject a reference".into(),
            ));
        }
        let actor_id = actor_id.into();
        if actor_id.trim().is_empty() {
            return Err(DomainError::InvalidValue("actor id is required".into()));
        }
        self.verification_status = VerificationStatus::Rejected;
        bump_version(self, actor_id, now)?;
        Ok(())
    }
}

fn bump_version(
    record: &mut ReferenceRecord,
    actor_id: String,
    now: DateTime<Utc>,
) -> Result<(), DomainError> {
    record.version = record
        .version
        .checked_add(1)
        .ok_or_else(|| DomainError::InvalidValue("record version overflow".into()))?;
    record.updated_by = actor_id;
    record.updated_at = now;
    Ok(())
}

pub fn validate_confidence(confidence: f64) -> Result<(), DomainError> {
    if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
        return Err(DomainError::InvalidConfidence(confidence.to_string()));
    }
    Ok(())
}
