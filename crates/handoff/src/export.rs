//! Handoff export: manifest assembly, rights re-check per asset, artifact pack and version rules
//! (P6-01). The manifest is the only description of a bundle; nothing is exported that a source
//! policy would refuse at export time.
use crate::manifest::{
    asset_member_path, safe_bundle_path, HandoffArtifact, HandoffManifest, HandoffValidation,
    ValidationStatus, MANIFEST_VERSION,
};
use chrono::{DateTime, Utc};
use di_application::RightsPort;
use di_asset_store::AssetStore;
use di_design_ir::{build_screen_specs, canonical_string, IrStore, ScreenSpecSet};
use di_domain::{AssetId, Operation};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub enum HandoffError {
    Storage(String),
    NotFound(String),
    NotActiveBaseline(String),
    ProjectMismatch(String),
    RightsDenied(Vec<String>),
    SpecBlocked(Vec<String>),
    Duplicate(String),
    ImmutableVersion(String),
    AssetMissing(String),
    Bundle(String),
    Invalid(String),
}

impl std::fmt::Display for HandoffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(d) => write!(f, "storage: {d}"),
            Self::NotFound(d) => write!(f, "not found: {d}"),
            Self::NotActiveBaseline(d) => write!(f, "baseline is not active: {d}"),
            Self::ProjectMismatch(d) => write!(f, "belongs to another project: {d}"),
            Self::RightsDenied(items) => write!(f, "rights denied at export: {}", items.join("; ")),
            Self::SpecBlocked(items) => {
                write!(f, "screen spec blocks the handoff: {}", items.join("; "))
            }
            Self::Duplicate(d) => write!(f, "identical handoff already exists: {d}"),
            Self::ImmutableVersion(d) => write!(f, "version content is immutable: {d}"),
            Self::AssetMissing(d) => write!(f, "asset not available: {d}"),
            Self::Bundle(d) => write!(f, "bundle: {d}"),
            Self::Invalid(d) => write!(f, "invalid: {d}"),
        }
    }
}
impl std::error::Error for HandoffError {}
impl From<rusqlite::Error> for HandoffError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Storage(e.to_string())
    }
}
impl From<di_application::AppError> for HandoffError {
    fn from(e: di_application::AppError) -> Self {
        Self::Storage(e.to_string())
    }
}

/// How the export picks its version. `Next` is the re-export path: a changed bundle always lands in
/// a new version. `Exact` is for a caller that must not silently move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionPolicy {
    Next,
    Exact(u32),
}

#[derive(Debug, Clone)]
pub struct ExportRequest {
    pub project_id: String,
    pub handoff_id: String,
    pub baseline_id: String,
    pub version: VersionPolicy,
    pub created_by: String,
    pub now: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct ExportOutcome {
    pub manifest: HandoffManifest,
    pub manifest_json: String,
    /// SHA-256 over the canonical manifest: the identity of one version's content.
    pub manifest_hash: String,
    pub version: u32,
    pub bundle_path: std::path::PathBuf,
    pub bundle_sha256: String,
    pub bundle_bytes: u64,
}

pub struct HandoffExporter<'a> {
    /// Directory bundles are written under; the manifest records the path relative to it.
    pub bundle_root: std::path::PathBuf,
    pub asset_store: &'a AssetStore,
    pub asset_namespace: String,
}

struct Baseline {
    ir_document_id: String,
    penpot_link_id: Option<String>,
    penpot_snapshot_hash: Option<String>,
}

impl<'a> HandoffExporter<'a> {
    fn baseline(&self, conn: &Connection, req: &ExportRequest) -> Result<Baseline, HandoffError> {
        let row = conn
            .query_row(
                "SELECT project_id, design_ir_document_id, penpot_link_id, penpot_snapshot_hash, status
                 FROM design_baselines WHERE id = ?1",
                params![req.baseline_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()?;
        let Some((project_id, ir_document_id, penpot_link_id, snapshot, status)) = row else {
            return Err(HandoffError::NotFound(format!(
                "baseline {}",
                req.baseline_id
            )));
        };
        if project_id != req.project_id {
            return Err(HandoffError::ProjectMismatch(req.baseline_id.clone()));
        }
        if status != "active" {
            return Err(HandoffError::NotActiveBaseline(format!(
                "{} is {status}",
                req.baseline_id
            )));
        }
        Ok(Baseline {
            ir_document_id,
            penpot_link_id,
            penpot_snapshot_hash: snapshot,
        })
    }

    fn ir(
        &self,
        conn: &Connection,
        req: &ExportRequest,
        baseline: &Baseline,
    ) -> Result<di_design_ir::IrRecord, HandoffError> {
        let project: Option<String> = conn
            .query_row(
                "SELECT project_id FROM design_ir_documents WHERE id = ?1",
                params![baseline.ir_document_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(project) = project else {
            return Err(HandoffError::NotFound(format!(
                "IR document {}",
                baseline.ir_document_id
            )));
        };
        if project != req.project_id {
            return Err(HandoffError::ProjectMismatch(baseline.ir_document_id.clone()));
        }
        // IrStore::get re-derives the content hash, so a tampered document cannot be exported.
        let version: i64 = conn.query_row(
            "SELECT version FROM design_ir_documents WHERE id = ?1",
            params![baseline.ir_document_id],
            |r| r.get(0),
        )?;
        let version = u32::try_from(version)
            .map_err(|_| HandoffError::Invalid(format!("IR version {version}")))?;
        IrStore::new(conn)
            .get(&req.project_id, version)
            .map_err(|e| HandoffError::Storage(e.to_string()))?
            .ok_or_else(|| {
                HandoffError::NotFound(format!("IR {} v{version}", req.project_id))
            })
    }

    /// Re-checks one asset against its source policy for `export` at `now`. Returns the
    /// attribution strings the policy demands.
    fn recheck_rights<P: RightsPort>(
        port: &P,
        asset_id: &str,
        now: DateTime<Utc>,
    ) -> Result<Vec<String>, String> {
        let id = AssetId::parse(asset_id).map_err(|e| format!("{asset_id}: {e}"))?;
        let rights = port
            .get_asset_rights(&id)
            .map_err(|e| format!("{asset_id}: {e}"))?
            .ok_or_else(|| format!("{asset_id}: no rights record"))?;
        if rights.policy_invalidated_at.is_some() {
            return Err(format!("{asset_id}: POLICY_INVALIDATED"));
        }
        if rights
            .retention_until
            .map(|t| t <= now)
            .unwrap_or(false)
        {
            return Err(format!("{asset_id}: RETENTION_EXPIRED"));
        }
        let policy_id = rights
            .policy_snapshot_id
            .ok_or_else(|| format!("{asset_id}: POLICY_MISSING"))?;
        let policy = port
            .get_policy(&policy_id)
            .map_err(|e| format!("{asset_id}: {e}"))?
            .ok_or_else(|| format!("{asset_id}: POLICY_MISSING"))?;
        policy
            .evaluate(Operation::Export, now)
            .map_err(|denial| format!("{asset_id}: {}", denial.code()))?;
        Ok(if policy.permissions.requires_attribution {
            vec![format!(
                "{} ({})",
                policy.source_id.as_str(),
                policy.origin.as_str()
            )]
        } else {
            Vec::new()
        })
    }

    pub fn export<P: RightsPort>(
        &self,
        conn: &Connection,
        port: &P,
        req: &ExportRequest,
    ) -> Result<ExportOutcome, HandoffError> {
        if !safe_bundle_path(&req.handoff_id) {
            return Err(HandoffError::Invalid(format!(
                "handoff id {}",
                req.handoff_id
            )));
        }
        let baseline = self.baseline(conn, req)?;
        let record = self.ir(conn, req, &baseline)?;
        let doc = &record.document;

        // A structural blocker cannot be handed off: the export would ship known-broken states.
        // An unsupported platform capability is not structural — it is marked below instead.
        let specs: ScreenSpecSet = build_screen_specs(doc);
        let blocked: Vec<String> = specs
            .blockers()
            .filter(|i| i.code != "platform_capability")
            .map(|i| format!("{} {}: {}", i.code, i.path, i.message))
            .collect();
        if !blocked.is_empty() {
            return Err(HandoffError::SpecBlocked(blocked));
        }
        if doc.platform_targets.is_empty() {
            return Err(HandoffError::Invalid("platform_targets is empty".into()));
        }

        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        let mut artifacts: Vec<HandoffArtifact> = Vec::new();
        let mut limitations: Vec<String> = Vec::new();
        let mut checks: Vec<Value> = Vec::new();

        // Design IR and its derived handoff views, each a content-addressed artifact.
        let ir_json = serde_json::to_vec_pretty(doc)
            .map_err(|e| HandoffError::Bundle(e.to_string()))?;
        push_artifact(
            &mut artifacts,
            &mut files,
            "artifact-design-ir",
            "design/ir.json",
            "application/json",
            "design_ir",
            ir_json,
            None,
        )?;
        let specs_json = serde_json::to_vec_pretty(&specs)
            .map_err(|e| HandoffError::Bundle(e.to_string()))?;
        push_artifact(
            &mut artifacts,
            &mut files,
            "artifact-screen-spec",
            "design/screen-spec.json",
            "application/json",
            "screen_spec",
            specs_json,
            None,
        )?;
        let tokens_json = serde_json::to_vec_pretty(&doc.tokens)
            .map_err(|e| HandoffError::Bundle(e.to_string()))?;
        push_artifact(
            &mut artifacts,
            &mut files,
            "artifact-tokens",
            "design/tokens.json",
            "application/json",
            "tokens",
            tokens_json,
            None,
        )?;
        let components: Vec<Value> = doc
            .components
            .iter()
            .map(|c| {
                json!({
                    "component_id": c.component_id,
                    "name": c.name,
                    "category": c.category,
                    "platforms": c.platforms,
                    "usage_rules": c.usage_rules,
                })
            })
            .collect();
        push_artifact(
            &mut artifacts,
            &mut files,
            "artifact-components",
            "design/components.json",
            "application/json",
            "component_catalog",
            serde_json::to_vec_pretty(&components)
                .map_err(|e| HandoffError::Bundle(e.to_string()))?,
            None,
        )?;
        let evidence = json!({
            "evidence_refs": doc.evidence_refs,
            "decision_refs": doc.decision_refs,
            "source_provenance": doc.source_provenance,
        });
        push_artifact(
            &mut artifacts,
            &mut files,
            "artifact-evidence",
            "design/evidence.json",
            "application/json",
            "evidence_index",
            serde_json::to_vec_pretty(&evidence)
                .map_err(|e| HandoffError::Bundle(e.to_string()))?,
            None,
        )?;

        // Every asset the IR references is re-checked against its policy at export time.
        let mut asset_refs: Vec<String> = specs
            .screens
            .iter()
            .flat_map(|s| s.asset_refs.iter().cloned())
            .collect();
        for component in &doc.components {
            collect_asset_refs(&component.root_node, &mut asset_refs);
        }
        asset_refs.sort();
        asset_refs.dedup();

        let mut denials: Vec<String> = Vec::new();
        for asset_ref in &asset_refs {
            let attribution = match Self::recheck_rights(port, asset_ref, req.now) {
                Ok(a) => a,
                Err(denial) => {
                    denials.push(denial);
                    continue;
                }
            };
            let id = AssetId::parse(asset_ref)
                .map_err(|e| HandoffError::Invalid(format!("{asset_ref}: {e}")))?;
            let row = conn
                .query_row(
                    "SELECT sha256, relative_path, mime_type FROM assets
                     WHERE id = ?1 AND deleted_at IS NULL",
                    params![asset_ref],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    },
                )
                .optional()?;
            let Some((sha, relative_path, mime_type)) = row else {
                denials.push(format!("{}: ASSET_MISSING", asset_ref.as_str()));
                continue;
            };
            let digest = di_domain::Sha256Digest::parse(sha.clone())
                .map_err(|e| HandoffError::Invalid(format!("{asset_ref}: {e}")))?;
            let bytes = self
                .asset_store
                .open_blob(&self.asset_namespace, &digest)
                .map_err(|e| HandoffError::AssetMissing(format!("{}: {e}", id.as_str())))?;
            let member = asset_member_path(asset_ref, &relative_path);
            push_artifact(
                &mut artifacts,
                &mut files,
                &format!("artifact-{asset_ref}"),
                &member,
                &mime_type,
                "asset",
                bytes,
                if attribution.is_empty() {
                    None
                } else {
                    Some(attribution)
                },
            )?;
        }
        if !denials.is_empty() {
            return Err(HandoffError::RightsDenied(denials));
        }
        checks.push(json!({
            "check": "rights_recheck",
            "status": "passed",
            "assets": asset_refs.len(),
        }));

        // Prototype and interaction support is stated, never implied.
        let mut unsupported: Vec<Value> = Vec::new();
        for screen in &specs.screens {
            for interaction in &screen.interactions {
                if interaction.evidence_status != di_design_ir::EvidenceStatus::Observed {
                    limitations.push(format!(
                        "interaction {} on {} is {}: the prototype is not reproduced, only described",
                        interaction.interaction_id,
                        screen.page_id,
                        evidence_status_str(interaction.evidence_status)
                    ));
                }
            }
            for (capability, state) in &screen.platform_capabilities {
                if state == "unsupported" {
                    unsupported.push(json!({
                        "platform": screen.platform,
                        "capability": capability,
                        "page_id": screen.page_id,
                    }));
                    limitations.push(format!(
                        "platform {} does not declare capability {capability} on {}",
                        screen.platform, screen.page_id
                    ));
                }
            }
            for issue in &screen.issues {
                limitations.push(format!("{} {}: {}", issue.code, issue.path, issue.message));
            }
        }
        for issue in &specs.issues {
            if issue.severity == "warning" {
                limitations.push(format!("{} {}: {}", issue.code, issue.path, issue.message));
            }
        }
        limitations.sort();
        limitations.dedup();
        checks.push(json!({
            "check": "screen_spec",
            "status": "passed",
            "screens": specs.screens.len(),
            "limitations": limitations.len(),
        }));

        let penpot_refs: Vec<Value> = baseline
            .penpot_link_id
            .as_ref()
            .map(|id| {
                vec![json!({
                    "kind": "penpot_link",
                    "id": id,
                    "snapshot_hash": baseline.penpot_snapshot_hash,
                })]
            })
            .unwrap_or_default();
        let contracts = vec![
            json!({
                "kind": "design_ir",
                "schema_version": doc.schema_version,
                "content_hash": record.content_hash,
                "version": doc.version,
            }),
            json!({
                "kind": "screen_spec",
                "screens": specs.screens.len(),
                "platforms": doc.platform_targets,
            }),
            json!({
                "kind": "platform_support",
                "unsupported": unsupported,
            }),
        ];
        checks.push(json!({
            "check": "platform_support",
            "status": if unsupported.is_empty() { "passed" } else { "passed_with_warnings" },
            "unsupported": unsupported.len(),
        }));

        let version = match req.version {
            VersionPolicy::Exact(v) => v,
            VersionPolicy::Next => {
                let max: Option<i64> = conn.query_row(
                    "SELECT MAX(version) FROM handoffs WHERE project_id = ?1",
                    params![req.project_id],
                    |r| r.get(0),
                )?;
                u32::try_from(max.unwrap_or(0))
                    .map_err(|_| HandoffError::Invalid("version overflow".into()))?
                    + 1
            }
        };
        if version == 0 {
            return Err(HandoffError::Invalid("version must be >= 1".into()));
        }

        let manifest = HandoffManifest {
            manifest_version: MANIFEST_VERSION.to_string(),
            project_id: req.project_id.clone(),
            handoff_id: req.handoff_id.clone(),
            version,
            created_at: req.now,
            design_baseline_id: req.baseline_id.clone(),
            design_ir_hash: record.content_hash.clone(),
            penpot_refs,
            platforms: doc.platform_targets.clone(),
            artifacts,
            contracts,
            validation: HandoffValidation {
                status: if limitations.is_empty() {
                    ValidationStatus::Passed
                } else {
                    ValidationStatus::PassedWithWarnings
                },
                checks,
                limitations,
            },
        };

        let manifest_json = canonical_string(
            &serde_json::to_value(&manifest).map_err(|e| HandoffError::Bundle(e.to_string()))?,
        )
        .map_err(|e| HandoffError::Bundle(e.to_string()))?;
        let manifest_hash = sha256_hex(manifest_json.as_bytes());

        // A version's content is immutable: an existing row either matches exactly or the caller
        // has to export a new version.
        let existing: Option<String> = conn
            .query_row(
                "SELECT manifest_json FROM handoffs WHERE project_id = ?1 AND version = ?2",
                params![req.project_id, version as i64],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(stored) = existing {
            let stored_hash = match serde_json::from_str::<Value>(&stored) {
                Ok(v) => canonical_string(&v)
                    .map(|c| sha256_hex(c.as_bytes()))
                    .unwrap_or_default(),
                Err(_) => String::new(),
            };
            return Err(if stored_hash == manifest_hash {
                HandoffError::Duplicate(format!(
                    "{} v{version} already holds this content; export a new version",
                    req.project_id
                ))
            } else {
                HandoffError::ImmutableVersion(format!(
                    "{} v{version} already holds different content; export a new version",
                    req.project_id
                ))
            });
        }

        let (bundle_bytes, bundle_sha256) = crate::bundle::write_bundle(&manifest_json, &files)?;
        let relative = format!("handoffs/{}.v{version}.zip", req.handoff_id);
        if !safe_bundle_path(&relative) {
            return Err(HandoffError::Invalid(relative));
        }
        let bundle_path = self.bundle_root.join(&relative);
        if let Some(parent) = bundle_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| HandoffError::Bundle(e.to_string()))?;
        }
        std::fs::write(&bundle_path, &bundle_bytes)
            .map_err(|e| HandoffError::Bundle(e.to_string()))?;

        conn.execute(
            "INSERT INTO handoffs(id, project_id, version, relative_path, manifest_json, created_at)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                format!("{}-v{version}", req.handoff_id),
                req.project_id,
                version as i64,
                relative,
                manifest_json,
                req.now.to_rfc3339(),
            ],
        )?;

        Ok(ExportOutcome {
            manifest,
            manifest_json,
            manifest_hash,
            version,
            bundle_path,
            bundle_sha256,
            bundle_bytes: bundle_bytes.len() as u64,
        })
    }
}

fn evidence_status_str(status: di_design_ir::EvidenceStatus) -> &'static str {
    match status {
        di_design_ir::EvidenceStatus::Observed => "observed",
        di_design_ir::EvidenceStatus::Inferred => "inferred",
        di_design_ir::EvidenceStatus::Unknown => "unknown",
    }
}

fn collect_asset_refs(node: &di_design_ir::Node, out: &mut Vec<String>) {
    if let Some(asset) = &node.asset_ref {
        out.push(asset.clone());
    }
    for child in &node.children {
        collect_asset_refs(child, out);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_artifact(
    artifacts: &mut Vec<HandoffArtifact>,
    files: &mut Vec<(String, Vec<u8>)>,
    artifact_id: &str,
    path: &str,
    media_type: &str,
    role: &str,
    bytes: Vec<u8>,
    rights_attribution: Option<Vec<String>>,
) -> Result<(), HandoffError> {
    if !safe_bundle_path(path) {
        return Err(HandoffError::Invalid(format!("bundle path {path}")));
    }
    artifacts.push(HandoffArtifact {
        artifact_id: artifact_id.to_string(),
        path: path.to_string(),
        media_type: media_type.to_string(),
        sha256: sha256_hex(&bytes),
        bytes: bytes.len() as u64,
        role: role.to_string(),
        rights_attribution,
    });
    files.push((path.to_string(), bytes));
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
