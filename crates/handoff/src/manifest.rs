//! The handoff manifest: the immutable, versioned description of one exported bundle.
//! Field set mirrors `contracts/schemas/handoff-manifest.schema.json` exactly (`deny_unknown_fields`).
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MANIFEST_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffArtifact {
    pub artifact_id: String,
    pub path: String,
    pub media_type: String,
    pub sha256: String,
    pub bytes: u64,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights_attribution: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationStatus {
    Passed,
    PassedWithWarnings,
    Failed,
}

impl ValidationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::PassedWithWarnings => "passed_with_warnings",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffValidation {
    pub status: ValidationStatus,
    pub checks: Vec<Value>,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HandoffManifest {
    pub manifest_version: String,
    pub project_id: String,
    pub handoff_id: String,
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub design_baseline_id: String,
    pub design_ir_hash: String,
    pub penpot_refs: Vec<Value>,
    pub platforms: Vec<String>,
    pub artifacts: Vec<HandoffArtifact>,
    pub contracts: Vec<Value>,
    pub validation: HandoffValidation,
}

/// A bundle path is relative, has no `..` segment and no leading separator, so a consumer that
/// extracts it cannot escape its own root.
pub fn safe_bundle_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// Bundle member name for an asset: the stored file name only, never the stored relative path.
pub fn asset_member_path(asset_id: &str, relative_path: &str) -> String {
    let name = relative_path
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty() && *n != "." && *n != "..")
        .unwrap_or("asset.bin");
    format!("assets/{asset_id}-{name}")
}
