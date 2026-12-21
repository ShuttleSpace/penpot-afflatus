//! Handoff bundle: manifest assembly, export-time rights re-check and deterministic zip (P6-01).
pub mod bundle;
pub mod export;
pub mod manifest;

pub use bundle::{read_bundle, write_bundle, BundleContents, MANIFEST_MEMBER};
pub use export::{
    sha256_hex, ExportOutcome, ExportRequest, HandoffError, HandoffExporter, VersionPolicy,
};
pub use manifest::{
    asset_member_path, safe_bundle_path, HandoffArtifact, HandoffManifest, HandoffValidation,
    ValidationStatus, MANIFEST_VERSION,
};
