//! Phase 3 observation, verification and analysis domain types.
use crate::phase2::validate_confidence;
use crate::{DomainError, EntityKind, SubjectType};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

fn nonempty(value: &str, field: &str) -> Result<(), DomainError> {
    if value.trim().is_empty() || value.chars().count() > 512 {
        return Err(DomainError::InvalidValue(format!(
            "{field} must be non-empty"
        )));
    }
    Ok(())
}

fn id_ok(value: &str, field: &str) -> Result<(), DomainError> {
    if value.is_empty()
        || value.len() > 128
        || !value.bytes().enumerate().all(|(i, b)| {
            b.is_ascii_alphanumeric() || (i > 0 && matches!(b, b'.' | b'_' | b':' | b'-'))
        })
    {
        return Err(DomainError::InvalidId(format!("{field}: {value}")));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinateSpace {
    ImagePixels,
    Normalized,
}

impl CoordinateSpace {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ImagePixels => "image_pixels",
            Self::Normalized => "normalized",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "image_pixels" => Ok(Self::ImagePixels),
            "normalized" => Ok(Self::Normalized),
            _ => Err(DomainError::InvalidValue(format!(
                "coordinate space: {value}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageSize {
    pub width: u32,
    pub height: u32,
}

impl ImageSize {
    pub fn new(width: u32, height: u32) -> Result<Self, DomainError> {
        if width == 0 || height == 0 || width > 100_000 || height > 100_000 {
            return Err(DomainError::InvalidValue("invalid image dimensions".into()));
        }
        Ok(Self { width, height })
    }
}

/// A bounding box tied to both a coordinate space and the original image dimensions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub space: CoordinateSpace,
    pub image_size: ImageSize,
}

impl BoundingBox {
    pub fn new(
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        space: CoordinateSpace,
        image_size: ImageSize,
    ) -> Result<Self, DomainError> {
        let values = [x, y, width, height];
        if values.iter().any(|v| !v.is_finite()) || width <= 0.0 || height <= 0.0 {
            return Err(DomainError::InvalidValue(
                "non-finite or non-positive bbox".into(),
            ));
        }
        let (max_x, max_y) = match space {
            CoordinateSpace::ImagePixels => (image_size.width as f64, image_size.height as f64),
            CoordinateSpace::Normalized => (1.0, 1.0),
        };
        if x < 0.0 || y < 0.0 || x + width > max_x + 1e-9 || y + height > max_y + 1e-9 {
            return Err(DomainError::InvalidValue(
                "bbox outside image bounds".into(),
            ));
        }
        Ok(Self {
            x,
            y,
            width,
            height,
            space,
            image_size,
        })
    }

    pub fn from_pixels(
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        image_size: ImageSize,
    ) -> Result<Self, DomainError> {
        Self::new(
            x,
            y,
            width,
            height,
            CoordinateSpace::ImagePixels,
            image_size,
        )
    }

    pub fn from_normalized(
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        image_size: ImageSize,
    ) -> Result<Self, DomainError> {
        Self::new(x, y, width, height, CoordinateSpace::Normalized, image_size)
    }

    pub fn to_normalized(self) -> Result<Self, DomainError> {
        if self.space == CoordinateSpace::Normalized {
            return Ok(self);
        }
        Self::from_normalized(
            self.x / self.image_size.width as f64,
            self.y / self.image_size.height as f64,
            self.width / self.image_size.width as f64,
            self.height / self.image_size.height as f64,
            self.image_size,
        )
    }

    pub fn to_pixels(self) -> Result<Self, DomainError> {
        if self.space == CoordinateSpace::ImagePixels {
            return Ok(self);
        }
        Self::from_pixels(
            self.x * self.image_size.width as f64,
            self.y * self.image_size.height as f64,
            self.width * self.image_size.width as f64,
            self.height * self.image_size.height as f64,
            self.image_size,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObservationStatus {
    Extracted,
    Verified,
    Rejected,
    Superseded,
}

impl ObservationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Extracted => "extracted",
            Self::Verified => "verified",
            Self::Rejected => "rejected",
            Self::Superseded => "superseded",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "extracted" => Ok(Self::Extracted),
            "verified" => Ok(Self::Verified),
            "rejected" => Ok(Self::Rejected),
            "superseded" => Ok(Self::Superseded),
            _ => Err(DomainError::InvalidValue(value.into())),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub id: String,
    pub entity_id: String,
    pub entity_kind: EntityKind,
    pub provider: String,
    pub model: String,
    pub source_ref: String,
    pub payload: serde_json::Value,
    pub confidence: f64,
    pub status: ObservationStatus,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Observation {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        entity_id: impl Into<String>,
        entity_kind: EntityKind,
        provider: impl Into<String>,
        model: impl Into<String>,
        source_ref: impl Into<String>,
        payload: serde_json::Value,
        confidence: f64,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let (id, entity_id, provider, model, source_ref) = (
            id.into(),
            entity_id.into(),
            provider.into(),
            model.into(),
            source_ref.into(),
        );
        id_ok(&id, "observation id")?;
        nonempty(&entity_id, "entity_id")?;
        nonempty(&provider, "provider")?;
        nonempty(&source_ref, "source_ref")?;
        if model.trim().is_empty() {
            return Err(DomainError::InvalidValue("model must be non-empty".into()));
        }
        validate_confidence(confidence)?;
        Ok(Self {
            id,
            entity_id,
            entity_kind,
            provider,
            model,
            source_ref,
            payload,
            confidence,
            status: ObservationStatus::Extracted,
            version: 1,
            created_at: now,
            updated_at: now,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub id: String,
    pub observation_id: String,
    pub parent_id: Option<String>,
    pub bbox: BoundingBox,
    pub label: String,
    pub confidence: f64,
    pub created_at: DateTime<Utc>,
}

impl Region {
    pub fn new(
        id: impl Into<String>,
        observation_id: impl Into<String>,
        parent_id: Option<String>,
        bbox: BoundingBox,
        label: impl Into<String>,
        confidence: f64,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let (id, observation_id, label) = (id.into(), observation_id.into(), label.into());
        id_ok(&id, "region id")?;
        id_ok(&observation_id, "observation_id")?;
        nonempty(&label, "label")?;
        if let Some(parent) = &parent_id {
            id_ok(parent, "parent_id")?;
            if parent == &id {
                return Err(DomainError::Cycle);
            }
        }
        validate_confidence(confidence)?;
        Ok(Self {
            id,
            observation_id,
            parent_id,
            bbox,
            label,
            confidence,
            created_at: now,
        })
    }
}

/// Validates that all parents exist, are in the same observation, and depth is bounded.
pub fn validate_region_tree(
    observation_id: &str,
    regions: &[Region],
    max_depth: usize,
) -> Result<(), DomainError> {
    if max_depth == 0 {
        return Err(DomainError::InvalidValue(
            "max depth must be positive".into(),
        ));
    }
    let mut parents = HashMap::new();
    for region in regions {
        if region.observation_id != observation_id {
            return Err(DomainError::InvalidValue(
                "region belongs to another observation".into(),
            ));
        }
        if parents
            .insert(region.id.as_str(), region.parent_id.as_deref())
            .is_some()
        {
            return Err(DomainError::DuplicateNode(region.id.clone()));
        }
    }
    for region in regions {
        let mut current = region.id.as_str();
        let mut depth = 1usize;
        let mut seen = HashSet::new();
        while let Some(Some(parent)) = parents.get(current) {
            if !seen.insert(current) || !parents.contains_key(parent) {
                return Err(DomainError::Cycle);
            }
            depth += 1;
            if depth > max_depth {
                return Err(DomainError::InvalidValue(format!(
                    "region tree exceeds max depth {max_depth}"
                )));
            }
            current = parent;
        }
        if !seen.insert(current) {
            return Err(DomainError::Cycle);
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationAction {
    Verify,
    Reject,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerificationEvent {
    pub id: String,
    pub observation_id: String,
    pub action: VerificationAction,
    pub actor_type: SubjectType,
    pub actor_id: String,
    pub note: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl VerificationEvent {
    pub fn new(
        id: impl Into<String>,
        observation_id: impl Into<String>,
        action: VerificationAction,
        actor_type: SubjectType,
        actor_id: impl Into<String>,
        note: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let (id, observation_id, actor_id) = (id.into(), observation_id.into(), actor_id.into());
        id_ok(&id, "verification id")?;
        id_ok(&observation_id, "observation_id")?;
        nonempty(&actor_id, "actor_id")?;
        if actor_type != SubjectType::HumanUser {
            return Err(DomainError::InvalidValue(
                "observations can only be verified or rejected by a human user".into(),
            ));
        }
        Ok(Self {
            id,
            observation_id,
            action,
            actor_type,
            actor_id,
            note,
            created_at: now,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObservationFact {
    pub id: String,
    pub observation_id: String,
    pub key: String,
    pub value: serde_json::Value,
    pub confidence: f64,
    pub verified_event_id: String,
    pub created_at: DateTime<Utc>,
}

impl ObservationFact {
    #[allow(clippy::too_many_arguments)]
    pub fn new_verified(
        id: impl Into<String>,
        observation_id: impl Into<String>,
        key: impl Into<String>,
        value: serde_json::Value,
        confidence: f64,
        verified_event_id: impl Into<String>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let (id, observation_id, key, verified_event_id) = (
            id.into(),
            observation_id.into(),
            key.into(),
            verified_event_id.into(),
        );
        id_ok(&id, "fact id")?;
        id_ok(&observation_id, "observation_id")?;
        id_ok(&verified_event_id, "verified_event_id")?;
        nonempty(&key, "fact key")?;
        validate_confidence(confidence)?;
        Ok(Self {
            id,
            observation_id,
            key,
            value,
            confidence,
            verified_event_id,
            created_at: now,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisCapability {
    Ocr,
    Vision,
    Embedding,
}

impl AnalysisCapability {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ocr => "ocr",
            Self::Vision => "vision",
            Self::Embedding => "embedding",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "ocr" => Ok(Self::Ocr),
            "vision" => Ok(Self::Vision),
            "embedding" => Ok(Self::Embedding),
            _ => Err(DomainError::InvalidValue(value.into())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisTaskStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
    TimedOut,
}

impl AnalysisTaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::TimedOut => "timed_out",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "queued" => Ok(Self::Queued),
            "running" => Ok(Self::Running),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            "timed_out" => Ok(Self::TimedOut),
            _ => Err(DomainError::InvalidValue(value.into())),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisTask {
    pub id: String,
    pub project_id: String,
    pub entity_id: String,
    pub entity_kind: EntityKind,
    pub asset_id: Option<String>,
    pub capability: AnalysisCapability,
    pub status: AnalysisTaskStatus,
    pub attempts: u32,
    pub max_attempts: u32,
    pub idempotency_key: String,
    pub input_ref: String,
    pub source_ref: String,
    pub policy_snapshot_id: String,
    pub metadata: serde_json::Value,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl AnalysisTask {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        project_id: impl Into<String>,
        entity_id: impl Into<String>,
        entity_kind: EntityKind,
        asset_id: Option<String>,
        capability: AnalysisCapability,
        max_attempts: u32,
        idempotency_key: impl Into<String>,
        input_ref: impl Into<String>,
        source_ref: impl Into<String>,
        policy_snapshot_id: impl Into<String>,
        metadata: serde_json::Value,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let (id, project_id, entity_id, idempotency_key, input_ref, source_ref, policy_snapshot_id) = (
            id.into(),
            project_id.into(),
            entity_id.into(),
            idempotency_key.into(),
            input_ref.into(),
            source_ref.into(),
            policy_snapshot_id.into(),
        );
        id_ok(&id, "task id")?;
        nonempty(&project_id, "project_id")?;
        nonempty(&entity_id, "entity_id")?;
        if let Some(asset) = &asset_id {
            nonempty(asset, "asset_id")?;
        }
        if max_attempts == 0 || max_attempts > 20 {
            return Err(DomainError::InvalidValue(
                "max_attempts must be 1..=20".into(),
            ));
        }
        nonempty(&idempotency_key, "idempotency_key")?;
        nonempty(&input_ref, "input_ref")?;
        nonempty(&source_ref, "source_ref")?;
        nonempty(&policy_snapshot_id, "policy_snapshot_id")?;
        Ok(Self {
            id,
            project_id,
            entity_id,
            entity_kind,
            asset_id,
            capability,
            status: AnalysisTaskStatus::Queued,
            attempts: 0,
            max_attempts,
            idempotency_key,
            input_ref,
            source_ref,
            policy_snapshot_id,
            metadata,
            error: None,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn transition(
        &mut self,
        to: AnalysisTaskStatus,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        use AnalysisTaskStatus::*;
        let allowed = matches!(
            (self.status, to),
            (Queued, Running | Cancelled)
                | (Running, Completed | Failed | Cancelled | TimedOut)
                | (TimedOut | Failed, Queued | Cancelled)
        );
        if !allowed {
            return Err(DomainError::InvalidTransition {
                from: self.status.as_str().into(),
                to: to.as_str().into(),
            });
        }
        if to == Running {
            if self.attempts >= self.max_attempts {
                return Err(DomainError::InvalidValue("attempt budget exhausted".into()));
            }
            self.attempts += 1;
        }
        self.status = to;
        self.updated_at = now;
        Ok(())
    }

    pub fn can_retry(&self) -> bool {
        matches!(
            self.status,
            AnalysisTaskStatus::Failed | AnalysisTaskStatus::TimedOut
        ) && self.attempts < self.max_attempts
    }
}
