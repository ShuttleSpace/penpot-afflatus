//! Change set model and the IR → Penpot operation compiler (P5-02).
use crate::snapshot::Snapshot;
use di_design_ir::{canonical_string, DesignIrDocument, Node, NodeKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    pub operation_id: String,
    #[serde(rename = "type")]
    pub op_type: String,
    pub target_ref: String,
    pub payload: Value,
    pub risk: Risk,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub precondition: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_result: Option<Value>,
}

impl Operation {
    /// Compiles one typed operation into plugin-context JavaScript. Never emits free-form code:
    /// every branch is derived from the typed payload, and string values are JSON-encoded.
    pub fn to_js(&self) -> String {
        let j = |v: &str| serde_json::to_string(v).unwrap_or_else(|_| "\"\"".into());
        let name = self
            .payload
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let nid = j(&self.target_ref);
        let num = |k: &str| self.payload.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let base = match self.op_type.as_str() {
            "create_page" => format!(
                "const pg = penpot.createPage(); pg.name = {}; penpot.openPage(pg); \
                 return {{ page_ref: pg.id, name: pg.name }};",
                j(name)
            ),
            "create_frame" => format!(
                "const b = penpot.createBoard(); b.name = {}; b.x = {}; b.y = {}; \
                 b.resize({}, {}); b.setPluginData('diw_node_id', {nid}); \
                 return {{ node_ref: b.id, name: b.name, type: b.type }};",
                j(name),
                num("x"),
                num("y"),
                num("width"),
                num("height")
            ),
            "create_shape" => {
                let ctor = if self.payload.get("shape_type").and_then(|v| v.as_str()) == Some("ellipse")
                {
                    "createEllipse"
                } else {
                    "createRectangle"
                };
                format!(
                    "const s = penpot.{ctor}(); s.name = {}; s.x = {}; s.y = {}; \
                     s.resize({}, {}); s.setPluginData('diw_node_id', {nid}); \
                     return {{ node_ref: s.id, name: s.name, type: s.type }};",
                    j(name),
                    num("x"),
                    num("y"),
                    num("width"),
                    num("height")
                )
            }
            "create_text" => format!(
                "const t = penpot.createText({}); t.name = {}; t.x = {}; t.y = {}; \
                 t.resize({}, {}); t.setPluginData('diw_node_id', {nid}); \
                 return {{ node_ref: t.id, name: t.name, type: t.type }};",
                j(self.payload.get("text").and_then(|v| v.as_str()).unwrap_or("")),
                j(name),
                num("x"),
                num("y"),
                num("width").max(1.0),
                num("height").max(1.0)
            ),
            "update_node" => {
                let patch = self.payload.get("patch").cloned().unwrap_or(Value::Null);
                let sets = [
                    ("name", "s.name = "),
                    ("x", "s.x = "),
                    ("y", "s.y = "),
                ]
                .iter()
                .filter_map(|(k, prefix)| {
                    patch.get(*k).map(|v| {
                        if k == &"name" {
                            format!("{prefix}{};", j(v.as_str().unwrap_or("")))
                        } else {
                            format!("{prefix}{};", v.as_f64().unwrap_or(0.0))
                        }
                    })
                })
                .collect::<Vec<_>>()
                .join(" ");
                let resize = if patch.get("width").is_some() || patch.get("height").is_some() {
                    format!(
                        "s.resize({}, {});",
                        patch.get("width").and_then(|v| v.as_f64()).unwrap_or(1.0),
                        patch.get("height").and_then(|v| v.as_f64()).unwrap_or(1.0)
                    )
                } else {
                    String::new()
                };
                format!(
                    "const all = penpot.currentPage.findShapes({{}}); \
                     const s = all.find(x => x.getPluginData && x.getPluginData('diw_node_id') === {nid}); \
                     if (!s) throw new Error('node not found'); {sets} {resize} \
                     return {{ node_ref: s.id, name: s.name, type: s.type }};"
                )
            }
            "delete_node" => format!(
                "const all = penpot.currentPage.findShapes({{}}); \
                 const s = all.find(x => x.getPluginData && x.getPluginData('diw_node_id') === {nid}); \
                 if (!s) throw new Error('node not found'); const id = s.id; s.remove(); \
                 return {{ removed: id }};"
            ),
            "create_image"
            | "create_component"
            | "create_component_instance"
            | "set_design_token"
            | "set_prototype_interaction" => format!(
                "throw new Error('operation {} has no verified compiler');",
                self.op_type
            ),
            _ => format!(
                "throw new Error('unknown operation {}');",
                self.op_type
            ),
        };
        format!("(() => {{ {base} }})()")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ownership {
    Engine,
    HumanManaged,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub approver: String,
    pub approved_at: chrono::DateTime<chrono::Utc>,
    pub approved_content_hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeSetStatus {
    Draft,
    Validated,
    AwaitingApproval,
    Approved,
    Applying,
    PartiallyApplied,
    Applied,
    Verified,
    Rejected,
    Blocked,
    Failed,
    NeedsReconciliation,
    Cancelled,
}

impl ChangeSetStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Validated => "validated",
            Self::AwaitingApproval => "awaiting_approval",
            Self::Approved => "approved",
            Self::Applying => "applying",
            Self::PartiallyApplied => "partially_applied",
            Self::Applied => "applied",
            Self::Verified => "verified",
            Self::Rejected => "rejected",
            Self::Blocked => "blocked",
            Self::Failed => "failed",
            Self::NeedsReconciliation => "needs_reconciliation",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeSet {
    pub id: String,
    pub project_id: String,
    pub penpot_link_id: String,
    pub session_ref: String,
    pub file_ref: String,
    pub base_snapshot_hash: String,
    pub content_hash: String,
    pub operations: Vec<Operation>,
    pub impact_summary: String,
    pub status: ChangeSetStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<Approval>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl ChangeSet {
    /// Hash over the compiled operations and the base snapshot they were compiled against.
    pub fn compute_content_hash(&self) -> String {
        let body = json!({
            "base_snapshot_hash": self.base_snapshot_hash,
            "operations": self.operations,
            "impact_summary": self.impact_summary,
        });
        let canonical = canonical_string(&body).unwrap_or_else(|_| body.to_string());
        let mut h = Sha256::new();
        h.update(canonical.as_bytes());
        format!("{:x}", h.finalize())
    }

    pub fn recompute(mut self) -> Self {
        self.content_hash = self.compute_content_hash();
        self
    }

    /// True when the recorded approval still binds this exact content and base snapshot.
    pub fn approval_valid(&self) -> bool {
        match &self.approval {
            Some(a) => {
                a.approved_content_hash == self.content_hash
                    && a.approved_content_hash == self.compute_content_hash()
                    && !a.approver.is_empty()
            }
            None => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnsupportedFeature {
    pub node_id: String,
    pub feature: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompileOutput {
    pub change_set: ChangeSet,
    pub unsupported: Vec<UnsupportedFeature>,
    /// Operations held back from automatic application because they are high-risk or deletes.
    pub withheld: Vec<Operation>,
}

/// Compiler inputs: base read-back, target IR, ownership of mapped nodes (unknown = human_managed)
/// and the identities to stamp on the change set.
pub struct CompileRequest<'a> {
    pub id: String,
    pub project_id: String,
    pub penpot_link_id: String,
    pub session_ref: String,
    pub file_ref: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub base: &'a Snapshot,
    pub ir: &'a DesignIrDocument,
    pub ownership: &'a dyn Fn(&str) -> Ownership,
}

pub fn compile(req: CompileRequest<'_>) -> CompileOutput {
    let mut operations = Vec::new();
    let mut unsupported = Vec::new();
    let mut withheld = Vec::new();

    for page in &req.ir.pages {
        compile_node(
            &page.root,
            req.base,
            &req.ownership,
            &mut operations,
            &mut unsupported,
            &mut withheld,
        );
    }

    // Snapshot nodes that the IR does not mention: only engine-owned nodes are candidates for
    // deletion, and deletes are high risk so they are withheld from automatic application.
    let mut ir_ids = std::collections::BTreeSet::new();
    for page in &req.ir.pages {
        collect_ids(&page.root, &mut ir_ids);
    }
    for shape in &req.base.shapes {
        let Some(nid) = shape.node_id.as_deref() else {
            continue; // unknown node: human_managed, never touched
        };
        if ir_ids.contains(nid) {
            continue;
        }
        match (req.ownership)(nid) {
            Ownership::HumanManaged => {
                unsupported.push(UnsupportedFeature {
                    node_id: nid.to_string(),
                    feature: "delete".into(),
                    reason: "node is human_managed; left untouched".into(),
                });
            }
            Ownership::Engine => {
                let precondition = req
                    .base
                    .node_hash(&shape.node_ref)
                    .map(|h| json!({ "expected_node_hash": h }));
                withheld.push(Operation {
                    operation_id: format!("delete_node.{nid}"),
                    op_type: "delete_node".into(),
                    target_ref: nid.to_string(),
                    payload: json!({ "expected_node_hash": precondition.as_ref().and_then(|p| p.get("expected_node_hash")).cloned().unwrap_or(Value::Null) }),
                    risk: Risk::High,
                    precondition,
                    expected_result: Some(json!({ "absent": true })),
                });
            }
        }
    }

    let impact_summary =
        format!(
        "{} operation(s): {} create, {} update; {} withheld (delete/high-risk); {} unsupported.",
        operations.len() + withheld.len(),
        operations.iter().filter(|o| o.op_type.starts_with("create_")).count(),
        operations.iter().filter(|o| o.op_type == "update_node").count(),
        withheld.len(),
        unsupported.len(),
    );

    let mut change_set = ChangeSet {
        id: req.id,
        project_id: req.project_id,
        penpot_link_id: req.penpot_link_id,
        session_ref: req.session_ref,
        file_ref: req.file_ref,
        base_snapshot_hash: req.base.snapshot_hash.clone(),
        content_hash: String::new(),
        operations,
        impact_summary,
        status: ChangeSetStatus::Draft,
        approval: None,
        created_at: req.created_at,
    };
    change_set.content_hash = change_set.compute_content_hash();

    CompileOutput {
        change_set,
        unsupported,
        withheld,
    }
}

fn collect_ids(node: &Node, out: &mut std::collections::BTreeSet<String>) {
    out.insert(node.node_id.clone());
    for c in &node.children {
        collect_ids(c, out);
    }
}

fn node_fingerprint(node: &Node) -> Value {
    json!({
        "name": node.name,
        "x": node.geometry.x,
        "y": node.geometry.y,
        "width": node.geometry.width,
        "height": node.geometry.height,
    })
}

fn compile_node(
    node: &Node,
    base: &Snapshot,
    ownership: &dyn Fn(&str) -> Ownership,
    operations: &mut Vec<Operation>,
    unsupported: &mut Vec<UnsupportedFeature>,
    withheld: &mut Vec<Operation>,
) {
    if let Some(motion) = &node.motion {
        unsupported.push(UnsupportedFeature {
            node_id: node.node_id.clone(),
            feature: "motion".into(),
            reason: "motion is not a Penpot operation in the gateway matrix".into(),
        });
        let _ = motion;
    }
    if !node.states.is_empty() {
        unsupported.push(UnsupportedFeature {
            node_id: node.node_id.clone(),
            feature: "states".into(),
            reason: "node states are not compiled by the Penpot adapter".into(),
        });
    }
    if node.variant.is_some() {
        unsupported.push(UnsupportedFeature {
            node_id: node.node_id.clone(),
            feature: "variant".into(),
            reason: "component variants are not compiled in Phase 5".into(),
        });
    }

    let mapped = base.by_node_id(&node.node_id);
    match mapped {
        None => match node.kind {
            NodeKind::Slot => unsupported.push(UnsupportedFeature {
                node_id: node.node_id.clone(),
                feature: "slot".into(),
                reason: "IR slot has no Penpot counterpart".into(),
            }),
            _ if node.geometry.width <= 0.0 || node.geometry.height <= 0.0 => {
                unsupported.push(UnsupportedFeature {
                    node_id: node.node_id.clone(),
                    feature: "zero_geometry".into(),
                    reason: "Penpot rejects non-positive frame/shape sizes".into(),
                });
            }
            NodeKind::Frame | NodeKind::Group | NodeKind::Path => operations.push(Operation {
                operation_id: format!("create_frame.{}", node.node_id),
                op_type: "create_frame".into(),
                target_ref: node.node_id.clone(),
                payload: create_frame_payload(node),
                risk: Risk::Low,
                precondition: Some(json!({ "base_snapshot_hash": base.snapshot_hash })),
                expected_result: Some(json!({ "name": node.name, "plugin_node_id": node.node_id })),
            }),
            NodeKind::Rectangle | NodeKind::Ellipse | NodeKind::Image => operations.push(Operation {
                operation_id: format!("create_shape.{}", node.node_id),
                op_type: "create_shape".into(),
                target_ref: node.node_id.clone(),
                payload: json!({
                    "name": node.name,
                    "shape_type": match node.kind { NodeKind::Ellipse => "ellipse", _ => "rect" },
                    "x": node.geometry.x, "y": node.geometry.y,
                    "width": node.geometry.width, "height": node.geometry.height,
                }),
                risk: Risk::Low,
                precondition: Some(json!({ "base_snapshot_hash": base.snapshot_hash })),
                expected_result: Some(json!({ "name": node.name, "plugin_node_id": node.node_id })),
            }),
            NodeKind::Text => operations.push(Operation {
                operation_id: format!("create_text.{}", node.node_id),
                op_type: "create_text".into(),
                target_ref: node.node_id.clone(),
                payload: json!({
                    "name": node.name,
                    "text": node.text_content.clone().unwrap_or_default(),
                    "x": node.geometry.x, "y": node.geometry.y,
                    "width": node.geometry.width.max(1.0),
                    "height": node.geometry.height.max(1.0),
                    "font_family": node.style.as_ref().and_then(|s| s.typography.as_ref()).map(|t| t.font_family.clone()).unwrap_or_else(|| "sourcesanspro".into()),
                    "font_size": node.style.as_ref().and_then(|s| s.typography.as_ref()).map(|t| t.font_size).unwrap_or(16.0),
                    "font_weight": node.style.as_ref().and_then(|s| s.typography.as_ref()).and_then(|t| t.font_weight).unwrap_or(400),
                }),
                risk: Risk::Low,
                precondition: Some(json!({ "base_snapshot_hash": base.snapshot_hash })),
                expected_result: Some(json!({ "name": node.name, "plugin_node_id": node.node_id })),
            }),
            NodeKind::ComponentInstance => unsupported.push(UnsupportedFeature {
                node_id: node.node_id.clone(),
                feature: "component_instance".into(),
                reason: "component instance needs a component mapping not present in this change set"
                    .into(),
            }),
        },
        Some(shape) => {
            let changed = node_fingerprint(node)
                != json!({
                    "name": shape.name,
                    "x": shape.x,
                    "y": shape.y,
                    "width": shape.width,
                    "height": shape.height,
                });
            if changed {
                if ownership(&node.node_id) == Ownership::HumanManaged {
                    unsupported.push(UnsupportedFeature {
                        node_id: node.node_id.clone(),
                        feature: "update".into(),
                        reason: "node is human_managed; change must be resolved by a human".into(),
                    });
                } else {
                    let expected = base.node_hash(&shape.node_ref);
                    operations.push(Operation {
                        operation_id: format!("update_node.{}", node.node_id),
                        op_type: "update_node".into(),
                        target_ref: node.node_id.clone(),
                        payload: json!({ "patch": node_fingerprint(node) }),
                        risk: Risk::Medium,
                        precondition: expected
                            .clone()
                            .map(|h| json!({ "expected_node_hash": h })),
                        expected_result: Some(json!({ "node_ref": shape.node_ref })),
                    });
                }
            }
        }
    }

    for child in &node.children {
        compile_node(child, base, ownership, operations, unsupported, withheld);
    }
}

fn create_frame_payload(node: &Node) -> Value {
    json!({
        "name": node.name,
        "x": node.geometry.x, "y": node.geometry.y,
        "width": node.geometry.width, "height": node.geometry.height,
        "layout_mode": match node.layout.as_ref().map(|l| l.mode.as_str()) {
            Some("stack") => "stack",
            Some("grid") => "grid",
            _ => "absolute",
        },
    })
}
