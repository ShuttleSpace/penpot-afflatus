//! Read-back snapshots of a Penpot page: the only source of truth for hashes and verification.
//!
//! `revn` is not usable as a version signal (Phase 0 probe: it stayed 0 across writes), so the
//! snapshot hash is derived from the read-back shapes themselves, canonically ordered.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnapshotShape {
    pub node_ref: String,
    pub name: String,
    pub shape_type: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub parent_ref: Option<String>,
    #[serde(default)]
    pub node_id: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub file_ref: String,
    pub page_name: String,
    pub shapes: Vec<SnapshotShape>,
    pub snapshot_hash: String,
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

impl Snapshot {
    /// Canonical hash: sha256 over shapes sorted by node_ref with geometry rounded to 1/1000.
    /// Geometry is rounded because Penpot returns float noise (0.01 degenerate shapes, export
    /// rounding) that no rewrite caused.
    pub fn from_shapes(file_ref: &str, page_name: &str, mut shapes: Vec<SnapshotShape>) -> Self {
        shapes.sort_by(|a, b| a.node_ref.cmp(&b.node_ref));
        for s in &mut shapes {
            s.x = round3(s.x);
            s.y = round3(s.y);
            s.width = round3(s.width);
            s.height = round3(s.height);
        }
        let hash = Self::hash_of(&shapes);
        Self {
            file_ref: file_ref.to_string(),
            page_name: page_name.to_string(),
            shapes,
            snapshot_hash: hash,
        }
    }

    pub fn hash_of(shapes: &[SnapshotShape]) -> String {
        let mut sorted = shapes.to_vec();
        sorted.sort_by(|a, b| a.node_ref.cmp(&b.node_ref));
        let json = serde_json::to_string(&sorted).unwrap_or_default();
        let mut h = Sha256::new();
        h.update(json.as_bytes());
        format!("{:x}", h.finalize())
    }

    pub fn shape(&self, node_ref: &str) -> Option<&SnapshotShape> {
        self.shapes.iter().find(|s| s.node_ref == node_ref)
    }

    pub fn by_node_id(&self, node_id: &str) -> Option<&SnapshotShape> {
        self.shapes
            .iter()
            .find(|s| s.node_id.as_deref() == Some(node_id))
    }

    /// Hash of one node, used as `update_node`/`delete_node` precondition and expected result.
    pub fn node_hash(&self, node_ref: &str) -> Option<String> {
        let shape = self.shape(node_ref)?;
        let json = serde_json::to_string(shape).unwrap_or_default();
        let mut h = Sha256::new();
        h.update(json.as_bytes());
        Some(format!("{:x}", h.finalize()))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeChange {
    pub node_ref: String,
    pub field: String,
    pub before: String,
    pub after: String,
}

/// Structural diff between two read-backs. Visual equivalence is judged separately by exporting
/// both states; this is the structural half of "verified".
pub fn diff(before: &Snapshot, after: &Snapshot) -> Vec<ShapeChange> {
    let mut out = Vec::new();
    for b in &before.shapes {
        match after.shape(&b.node_ref) {
            None => out.push(ShapeChange {
                node_ref: b.node_ref.clone(),
                field: "present".into(),
                before: "true".into(),
                after: "false".into(),
            }),
            Some(a) => {
                for (field, x, y) in [
                    ("name", b.name.clone(), a.name.clone()),
                    ("type", b.shape_type.clone(), a.shape_type.clone()),
                    ("x", b.x.to_string(), a.x.to_string()),
                    ("y", b.y.to_string(), a.y.to_string()),
                    ("width", b.width.to_string(), a.width.to_string()),
                    ("height", b.height.to_string(), a.height.to_string()),
                    ("text", json_or_empty(&b.text), json_or_empty(&a.text)),
                ] {
                    if x != y {
                        out.push(ShapeChange {
                            node_ref: b.node_ref.clone(),
                            field: field.to_string(),
                            before: x,
                            after: y,
                        });
                    }
                }
            }
        }
    }
    for a in &after.shapes {
        if before.shape(&a.node_ref).is_none() {
            out.push(ShapeChange {
                node_ref: a.node_ref.clone(),
                field: "present".into(),
                before: "false".into(),
                after: "true".into(),
            });
        }
    }
    out
}

fn json_or_empty(v: &Option<String>) -> String {
    v.clone().unwrap_or_default()
}
