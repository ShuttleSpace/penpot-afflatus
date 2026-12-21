//! Pure domain model. No database, UI, network or SDK dependencies belong here.
pub mod phase2;
pub mod phase3;
pub mod phase4;
use chrono::{DateTime, Utc};
pub use phase2::*;
pub use phase3::*;
pub use phase4::*;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::str::FromStr;

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    InvalidId(String),
    InvalidHash(String),
    InvalidConfidence(String),
    InvalidValue(String),
    Cycle,
    DuplicateNode(String),
    UnknownNode(String),
    InvalidTransition { from: String, to: String },
    PolicyDenied(String),
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidId(s) => write!(f, "invalid id: {s}"),
            Self::InvalidHash(s) => write!(f, "invalid sha256: {s}"),
            Self::InvalidConfidence(s) => write!(f, "invalid confidence: {s}"),
            Self::InvalidValue(s) => write!(f, "invalid value: {s}"),
            Self::Cycle => write!(f, "graph contains a cycle"),
            Self::DuplicateNode(s) => write!(f, "duplicate node: {s}"),
            Self::UnknownNode(s) => write!(f, "unknown node: {s}"),
            Self::InvalidTransition { from, to } => {
                write!(f, "invalid task transition: {from} -> {to}")
            }
            Self::PolicyDenied(code) => write!(f, "policy denied: {code}"),
        }
    }
}

impl std::error::Error for DomainError {}

fn valid_id(s: &str) -> bool {
    let len = s.len();
    if !(1..=128).contains(&len) {
        return false;
    }
    let mut bytes = s.bytes();
    match bytes.next() {
        Some(b) if b.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

macro_rules! id_newtype {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
        #[cfg_attr(feature = "serde", serde(transparent))]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: impl Into<String>) -> Result<Self, DomainError> {
                let value = value.into();
                if !valid_id(&value) {
                    return Err(DomainError::InvalidId(value));
                }
                Ok(Self(value))
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
        impl FromStr for $name {
            type Err = DomainError;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::parse(s)
            }
        }
        impl TryFrom<String> for $name {
            type Error = DomainError;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::parse(value)
            }
        }
        impl TryFrom<&str> for $name {
            type Error = DomainError;
            fn try_from(value: &str) -> Result<Self, Self::Error> {
                Self::parse(value)
            }
        }
    };
}

id_newtype!(ProjectId);
id_newtype!(AssetId);
id_newtype!(SourceId);
id_newtype!(PolicySnapshotId);
id_newtype!(GrantId);
id_newtype!(JobId);
id_newtype!(WorkflowRunId);
id_newtype!(TaskId);
id_newtype!(OutboxEventId);
id_newtype!(EventId);
id_newtype!(IdempotencyKey);

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Sha256Digest(String);

impl Sha256Digest {
    pub fn parse(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(DomainError::InvalidHash(value));
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Sha256Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Sha256Digest {
    type Err = DomainError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Confidence(f32);

impl Confidence {
    pub fn new(value: f32) -> Result<Self, DomainError> {
        if value.is_finite() && (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(DomainError::InvalidConfidence(value.to_string()))
        }
    }
    pub fn value(self) -> f32 {
        self.0
    }
}

impl FromStr for Confidence {
    type Err = DomainError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let value = s
            .parse::<f32>()
            .map_err(|_| DomainError::InvalidConfidence(s.to_string()))?;
        Self::new(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Platform {
    Ios,
    Android,
    Web,
    Desktop,
    Harmonyos,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum SubjectType {
    HumanUser,
    AgentHost,
    EngineService,
    SystemJob,
    SourceAdapter,
    PenpotGateway,
}

impl SubjectType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HumanUser => "human_user",
            Self::AgentHost => "agent_host",
            Self::EngineService => "engine_service",
            Self::SystemJob => "system_job",
            Self::SourceAdapter => "source_adapter",
            Self::PenpotGateway => "penpot_gateway",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "human_user" => Ok(Self::HumanUser),
            "agent_host" => Ok(Self::AgentHost),
            "engine_service" => Ok(Self::EngineService),
            "system_job" => Ok(Self::SystemJob),
            "source_adapter" => Ok(Self::SourceAdapter),
            "penpot_gateway" => Ok(Self::PenpotGateway),
            _ => Err(DomainError::InvalidValue(value.to_string())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Operation {
    Display,
    AnalyzeTransiently,
    StoreMetadata,
    PersistBinary,
    Cache,
    IndexText,
    StoreDerivedSummary,
    Embed,
    Export,
}

impl Operation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Display => "display",
            Self::AnalyzeTransiently => "analyze_transiently",
            Self::StoreMetadata => "store_metadata",
            Self::PersistBinary => "persist_binary",
            Self::Cache => "cache",
            Self::IndexText => "index_text",
            Self::StoreDerivedSummary => "store_derived_summary",
            Self::Embed => "embed",
            Self::Export => "export",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Ok(match value {
            "display" => Self::Display,
            "analyze_transiently" => Self::AnalyzeTransiently,
            "store_metadata" => Self::StoreMetadata,
            "persist_binary" => Self::PersistBinary,
            "cache" => Self::Cache,
            "index_text" => Self::IndexText,
            "store_derived_summary" => Self::StoreDerivedSummary,
            "embed" => Self::Embed,
            "export" => Self::Export,
            _ => return Err(DomainError::InvalidValue(value.to_string())),
        })
    }
}

/// Independent per-operation permission vector. Every boolean defaults to false.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(default, deny_unknown_fields))]
pub struct OperationFlags {
    pub can_display: bool,
    pub can_analyze_transiently: bool,
    pub can_store_metadata: bool,
    pub can_persist_binary: bool,
    pub can_cache: bool,
    pub can_index_text: bool,
    pub can_store_derived_summary: bool,
    pub can_embed: bool,
    pub can_export: bool,
    pub requires_attribution: bool,
    pub retention_ttl_seconds: u64,
}

impl Default for OperationFlags {
    fn default() -> Self {
        Self {
            can_display: false,
            can_analyze_transiently: false,
            can_store_metadata: false,
            can_persist_binary: false,
            can_cache: false,
            can_index_text: false,
            can_store_derived_summary: false,
            can_embed: false,
            can_export: false,
            requires_attribution: true,
            retention_ttl_seconds: 0,
        }
    }
}

impl OperationFlags {
    pub fn allow(&self, op: Operation) -> bool {
        match op {
            Operation::Display => self.can_display,
            Operation::AnalyzeTransiently => self.can_analyze_transiently,
            Operation::StoreMetadata => self.can_store_metadata,
            Operation::PersistBinary => self.can_persist_binary,
            Operation::Cache => self.can_cache,
            Operation::IndexText => self.can_index_text,
            Operation::StoreDerivedSummary => self.can_store_derived_summary,
            Operation::Embed => self.can_embed,
            Operation::Export => self.can_export,
        }
    }

    /// Strictest intersection: a permission is allowed only if every input allows it.
    pub fn intersect_all(policies: &[Self]) -> Self {
        let Some(first) = policies.first() else {
            return Self::default();
        };
        let mut result = *first;
        for other in &policies[1..] {
            result.can_display &= other.can_display;
            result.can_analyze_transiently &= other.can_analyze_transiently;
            result.can_store_metadata &= other.can_store_metadata;
            result.can_persist_binary &= other.can_persist_binary;
            result.can_cache &= other.can_cache;
            result.can_index_text &= other.can_index_text;
            result.can_store_derived_summary &= other.can_store_derived_summary;
            result.can_embed &= other.can_embed;
            result.can_export &= other.can_export;
            result.requires_attribution |= other.requires_attribution;
            result.retention_ttl_seconds = result
                .retention_ttl_seconds
                .min(other.retention_ttl_seconds);
        }
        result
    }

    /// A child policy may restrict its inherited intersection, never broaden it.
    pub fn is_within(&self, parent_intersection: &Self) -> bool {
        let ordered_ops = [
            Operation::Display,
            Operation::AnalyzeTransiently,
            Operation::StoreMetadata,
            Operation::PersistBinary,
            Operation::Cache,
            Operation::IndexText,
            Operation::StoreDerivedSummary,
            Operation::Embed,
            Operation::Export,
        ];
        ordered_ops
            .iter()
            .all(|op| !self.allow(*op) || parent_intersection.allow(*op))
            && (self.requires_attribution || !parent_intersection.requires_attribution)
            && self.retention_ttl_seconds <= parent_intersection.retention_ttl_seconds
    }

    pub fn from_policy_json(value: &serde_json::Value) -> Result<Self, DomainError> {
        let get = |key: &str| value.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
        let ttl = value
            .get("retention_ttl_seconds")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        Ok(Self {
            can_display: get("can_display"),
            can_analyze_transiently: get("can_analyze_transiently"),
            can_store_metadata: get("can_store_metadata"),
            can_persist_binary: get("can_persist_binary"),
            can_cache: get("can_cache"),
            can_index_text: get("can_index_text"),
            can_store_derived_summary: get("can_store_derived_summary"),
            can_embed: get("can_embed"),
            can_export: get("can_export"),
            requires_attribution: value
                .get("requires_attribution")
                .and_then(|v| v.as_bool())
                .unwrap_or(true),
            retention_ttl_seconds: ttl,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum OriginKind {
    UserOwned,
    OpenLicensed,
    AuthorizedExternal,
    TransientExternal,
    Unknown,
}

impl OriginKind {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Ok(match value {
            "user_owned" => Self::UserOwned,
            "open_licensed" => Self::OpenLicensed,
            "authorized_external" => Self::AuthorizedExternal,
            "transient_external" => Self::TransientExternal,
            "unknown" => Self::Unknown,
            _ => return Err(DomainError::InvalidValue(value.to_string())),
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UserOwned => "user_owned",
            Self::OpenLicensed => "open_licensed",
            Self::AuthorizedExternal => "authorized_external",
            Self::TransientExternal => "transient_external",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum PolicyStatus {
    PendingReview,
    Active,
    Revoked,
    Expired,
    Unknown,
}

impl PolicyStatus {
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Ok(match value {
            "pending_review" | "pending" => Self::PendingReview,
            "active" | "approved" => Self::Active,
            "revoked" => Self::Revoked,
            "expired" => Self::Expired,
            "unknown" | "quarantine" => Self::Unknown,
            _ => return Err(DomainError::InvalidValue(value.to_string())),
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PendingReview => "pending_review",
            Self::Active => "active",
            Self::Revoked => "revoked",
            Self::Expired => "expired",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyDenial {
    Missing,
    UnknownOrigin,
    UnknownStatus,
    PendingReview,
    Revoked,
    Expired,
    PermissionNotGranted,
}

impl PolicyDenial {
    pub fn code(self) -> &'static str {
        match self {
            Self::Missing => "POLICY_MISSING",
            Self::UnknownOrigin => "POLICY_UNKNOWN_ORIGIN",
            Self::UnknownStatus => "POLICY_UNKNOWN_STATUS",
            Self::PendingReview => "POLICY_PENDING_REVIEW",
            Self::Revoked => "POLICY_REVOKED",
            Self::Expired => "POLICY_EXPIRED",
            Self::PermissionNotGranted => "POLICY_PERMISSION_NOT_GRANTED",
        }
    }
}

impl fmt::Display for PolicyDenial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePolicy {
    pub id: PolicySnapshotId,
    pub source_id: SourceId,
    pub version: String,
    pub origin: OriginKind,
    pub status: PolicyStatus,
    pub permissions: OperationFlags,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl SourcePolicy {
    pub fn evaluate(&self, operation: Operation, now: DateTime<Utc>) -> Result<(), PolicyDenial> {
        if self.status == PolicyStatus::Revoked || self.revoked_at.is_some() {
            return Err(PolicyDenial::Revoked);
        }
        if self.status == PolicyStatus::Unknown {
            return Err(PolicyDenial::UnknownStatus);
        }
        if self.origin == OriginKind::Unknown {
            return Err(PolicyDenial::UnknownOrigin);
        }
        if self.status == PolicyStatus::PendingReview {
            return Err(PolicyDenial::PendingReview);
        }
        if self.status == PolicyStatus::Expired
            || self.expires_at.map(|t| t <= now).unwrap_or(false)
        {
            return Err(PolicyDenial::Expired);
        }
        if self.status != PolicyStatus::Active {
            return Err(PolicyDenial::UnknownStatus);
        }
        if !self.permissions.allow(operation) {
            return Err(PolicyDenial::PermissionNotGranted);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub id: GrantId,
    pub subject_type: SubjectType,
    pub subject_id: String,
    pub capability: String,
    pub resource_scope: String,
    pub action: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl Grant {
    pub fn is_active(&self, now: DateTime<Utc>) -> bool {
        self.revoked_at.is_none() && self.expires_at.map(|t| t > now).unwrap_or(true)
    }

    pub fn permits(&self, capability: &str, action: &str, resource_id: &str) -> bool {
        (self.capability == "*" || self.capability == capability)
            && (self.action == "*" || self.action == action)
            && scope_matches(&self.resource_scope, resource_id)
    }
}

fn scope_matches(scope: &str, resource_id: &str) -> bool {
    if scope == "*" || scope == resource_id {
        return true;
    }
    if let Some(prefix) = scope.strip_suffix('*') {
        return resource_id.starts_with(prefix);
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationRequest<'a> {
    pub capability: &'a str,
    pub action: &'a str,
    pub resource_id: &'a str,
}

/// Generic DAG check used for workflow tasks and asset lineage. Returns an error on any cycle,
/// self-edge, duplicate edge target or unknown node reference.
pub fn validate_acyclic(nodes: &[String], edges: &[(String, String)]) -> Result<(), DomainError> {
    let mut present = HashSet::new();
    for node in nodes {
        if !present.insert(node.clone()) {
            return Err(DomainError::DuplicateNode(node.clone()));
        }
    }
    let mut adjacency: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut indegree: HashMap<&str, usize> = nodes.iter().map(|n| (n.as_str(), 0)).collect();
    for (from, to) in edges {
        let from_s = from.as_str();
        let to_s = to.as_str();
        if !present.contains(from) {
            return Err(DomainError::UnknownNode(from.clone()));
        }
        if !present.contains(to) {
            return Err(DomainError::UnknownNode(to.clone()));
        }
        if from == to {
            return Err(DomainError::Cycle);
        }
        adjacency.entry(from_s).or_default().push(to_s);
        *indegree.get_mut(to_s).unwrap() += 1;
    }
    let mut queue: Vec<&str> = indegree
        .iter()
        .filter(|(_, d)| **d == 0)
        .map(|(n, _)| *n)
        .collect();
    let mut visited = 0usize;
    let mut cursor = 0usize;
    while cursor < queue.len() {
        let node = queue[cursor];
        cursor += 1;
        visited += 1;
        if let Some(nexts) = adjacency.get(node) {
            for next in nexts {
                let d = indegree.get_mut(*next).unwrap();
                *d -= 1;
                if *d == 0 {
                    queue.push(*next);
                }
            }
        }
    }
    if visited == nodes.len() {
        Ok(())
    } else {
        Err(DomainError::Cycle)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum WorkflowTaskState {
    Pending,
    Ready,
    Running,
    WaitingApproval,
    Succeeded,
    Failed,
    Blocked,
    Cancelled,
}

impl WorkflowTaskState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::WaitingApproval => "waiting_approval",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Blocked => "blocked",
            Self::Cancelled => "cancelled",
        }
    }
    pub fn parse(value: &str) -> Result<Self, DomainError> {
        Ok(match value {
            "pending" => Self::Pending,
            "ready" => Self::Ready,
            "running" => Self::Running,
            "waiting_approval" => Self::WaitingApproval,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "blocked" => Self::Blocked,
            "cancelled" => Self::Cancelled,
            _ => return Err(DomainError::InvalidValue(value.to_string())),
        })
    }
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Cancelled)
    }
    pub fn can_transition_to(self, next: Self) -> bool {
        use WorkflowTaskState::*;
        matches!(
            (self, next),
            (Pending, Ready)
                | (Ready, Running)
                | (Ready, Blocked)
                | (Ready, Cancelled)
                | (Pending, Cancelled)
                | (Running, Succeeded)
                | (Running, Failed)
                | (Running, WaitingApproval)
                | (Running, Blocked)
                | (Running, Cancelled)
                | (WaitingApproval, Running)
                | (WaitingApproval, Succeeded)
                | (WaitingApproval, Failed)
                | (WaitingApproval, Blocked)
                | (WaitingApproval, Cancelled)
                | (Failed, Ready)
                | (Failed, Blocked)
                | (Failed, Cancelled)
                | (Blocked, Ready)
                | (Blocked, Cancelled)
        )
    }
    pub fn validate_transition(self, next: Self) -> Result<(), DomainError> {
        if self.can_transition_to(next) {
            Ok(())
        } else {
            Err(DomainError::InvalidTransition {
                from: self.as_str().to_string(),
                to: next.as_str().to_string(),
            })
        }
    }
}

/// Bounded exponential backoff in seconds: base * 2^(attempt-1), capped at max.
pub fn backoff_seconds(attempt: u32, base_seconds: i64, max_seconds: i64) -> i64 {
    if base_seconds <= 0 || max_seconds <= 0 {
        return 0;
    }
    let shift = attempt.saturating_sub(1).min(20);
    base_seconds.saturating_mul(1i64 << shift).min(max_seconds)
}
