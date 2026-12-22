//! Design IR: versioned, platform-neutral DTOs, structural validation, canonical hashing and
//! persistence. The IR is the Workbench's own intent document; it never copies Penpot truth and
//! only records references, versions and snapshot hashes.
pub mod screen_spec;
pub use screen_spec::*;

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq)]
pub struct IrError(pub String);

impl std::fmt::Display for IrError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for IrError {}

fn err<T>(msg: impl Into<String>) -> Result<T, IrError> {
    Err(IrError(msg.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IrStatus {
    Draft,
    Validated,
    Approved,
    Superseded,
    Rejected,
}

impl IrStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Validated => "validated",
            Self::Approved => "approved",
            Self::Superseded => "superseded",
            Self::Rejected => "rejected",
        }
    }
    pub fn parse(value: &str) -> Result<Self, IrError> {
        Ok(match value {
            "draft" => Self::Draft,
            "validated" => Self::Validated,
            "approved" => Self::Approved,
            "superseded" => Self::Superseded,
            "rejected" => Self::Rejected,
            _ => return err(format!("unknown IR status: {value}")),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Frame,
    Group,
    Rectangle,
    Ellipse,
    Path,
    Text,
    Image,
    ComponentInstance,
    Slot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Tap,
    LongPress,
    Hover,
    Focus,
    Submit,
    Dismiss,
    SystemEvent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Navigate,
    SetState,
    Toggle,
    OpenOverlay,
    CloseOverlay,
    Submit,
    ScrollTo,
    Select,
    CustomTyped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceStatus {
    Observed,
    Inferred,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStatus {
    Unverified,
    MachineExtracted,
    HumanVerified,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_scale: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Canvas {
    pub width: f64,
    pub height: f64,
    pub reference_viewport: Viewport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Geometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_content: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distribution: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizing: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Typography {
    pub font_family: String,
    pub font_size: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_align: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decoration: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Vec<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<Typography>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeState {
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_overrides: Option<BTreeMap<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interaction {
    pub interaction_id: String,
    pub trigger: Trigger,
    pub action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_page_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platforms: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    pub motion_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reduced_motion_behavior: Option<String>,
    pub evidence_status: EvidenceStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accessibility {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decorative: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub evidence_refs: Vec<String>,
    pub decision_refs: Vec<String>,
    pub policy_snapshot_refs: Vec<String>,
    pub verification_status: VerificationStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub node_id: String,
    pub kind: NodeKind,
    pub name: String,
    pub geometry: Geometry,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<Style>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessibility: Option<Accessibility>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<NodeState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interactions: Vec<Interaction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<Provenance>,
    #[serde(default)]
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IrToken {
    pub token_id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub token_type: String,
    pub value: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub status: String,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub component_id: String,
    pub name: String,
    pub category: String,
    pub root_node: Node,
    #[serde(default)]
    pub variants: Vec<Value>,
    #[serde(default)]
    pub properties: Vec<Value>,
    #[serde(default)]
    pub slots: Vec<Value>,
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(default)]
    pub usage_rules: Vec<String>,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub page_id: String,
    pub name: String,
    pub platform: String,
    pub viewport: Viewport,
    pub root: Node,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    #[serde(default)]
    pub decision_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignIrDocument {
    pub schema_version: String,
    pub document_id: String,
    pub project_id: String,
    pub version: u32,
    pub title: String,
    pub unit: String,
    pub platform_targets: Vec<String>,
    pub canvas: Canvas,
    #[serde(default)]
    pub tokens: Vec<IrToken>,
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub pages: Vec<Page>,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    #[serde(default)]
    pub decision_refs: Vec<String>,
    #[serde(default)]
    pub source_provenance: Vec<Value>,
    pub created_at: DateTime<Utc>,
    pub created_by: String,
    pub status: IrStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warning,
    Blocker,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrIssue {
    pub code: &'static str,
    pub severity: Severity,
    pub path: String,
    pub message: String,
}

impl IrIssue {
    fn blocker(code: &'static str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Blocker,
            path: path.into(),
            message: message.into(),
        }
    }
    fn warning(code: &'static str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            path: path.into(),
            message: message.into(),
        }
    }
}

pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .next()
            .map(|b| b.is_ascii_alphanumeric())
            .unwrap_or(false)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
}

fn finite(value: f64) -> bool {
    value.is_finite()
}

/// Depth-first walk that rejects revisits, so a node graph that shares or cycles a node is caught.
fn walk_node<F: FnMut(&Node, &str)>(node: &Node, path: &str, visit: &mut F) {
    visit(node, path);
    for (index, child) in node.children.iter().enumerate() {
        walk_node(child, &format!("{path}.children[{index}]"), visit);
    }
}

pub struct IrValidator;

impl IrValidator {
    /// Structural validation. Blockers prevent persistence; warnings stay visible on the document.
    pub fn validate(doc: &DesignIrDocument) -> Vec<IrIssue> {
        let mut issues = Vec::new();
        if doc.schema_version != SCHEMA_VERSION {
            issues.push(IrIssue::blocker(
                "schema_version",
                "schema_version",
                format!("expected {SCHEMA_VERSION}, got {}", doc.schema_version),
            ));
        }
        for (field, value) in [
            ("document_id", &doc.document_id),
            ("project_id", &doc.project_id),
        ] {
            if !valid_id(value) {
                issues.push(IrIssue::blocker("invalid_id", field, "invalid identifier"));
            }
        }
        if doc.version == 0 {
            issues.push(IrIssue::blocker(
                "version",
                "version",
                "version must be positive",
            ));
        }
        if doc.title.trim().is_empty() || doc.title.trim() != doc.title {
            issues.push(IrIssue::blocker("title", "title", "title must be trimmed"));
        }
        if doc.unit != "logical_px" {
            issues.push(IrIssue::blocker(
                "unit",
                "unit",
                "coordinate space must be declared as logical_px",
            ));
        }
        if doc.platform_targets.is_empty() {
            issues.push(IrIssue::blocker(
                "platform_targets",
                "platform_targets",
                "at least one platform target is required",
            ));
        }
        for (field, value) in [
            ("canvas.width", doc.canvas.width),
            ("canvas.height", doc.canvas.height),
            (
                "canvas.reference_viewport.width",
                doc.canvas.reference_viewport.width,
            ),
            (
                "canvas.reference_viewport.height",
                doc.canvas.reference_viewport.height,
            ),
        ] {
            if !finite(value) || value <= 0.0 {
                issues.push(IrIssue::blocker(
                    "geometry",
                    field,
                    "canvas geometry must be finite and positive",
                ));
            }
        }

        // Tokens: unique ids and names, known types, alias targets exist with a matching type.
        let mut token_ids: HashMap<&str, &IrToken> = HashMap::new();
        let mut token_names: HashSet<&str> = HashSet::new();
        for (index, token) in doc.tokens.iter().enumerate() {
            let path = format!("tokens[{index}]");
            if !valid_id(&token.token_id) {
                issues.push(IrIssue::blocker(
                    "invalid_id",
                    format!("{path}.token_id"),
                    "invalid token id",
                ));
            }
            if token_ids.insert(token.token_id.as_str(), token).is_some() {
                issues.push(IrIssue::blocker(
                    "duplicate_id",
                    format!("{path}.token_id"),
                    format!("duplicate token id {}", token.token_id),
                ));
            }
            if !token_names.insert(token.name.as_str()) {
                issues.push(IrIssue::blocker(
                    "duplicate_name",
                    format!("{path}.name"),
                    format!("duplicate token name {}", token.name),
                ));
            }
            if !matches!(
                token.token_type.as_str(),
                "color"
                    | "typography"
                    | "spacing"
                    | "radius"
                    | "shadow"
                    | "opacity"
                    | "border"
                    | "other"
            ) {
                issues.push(IrIssue::blocker(
                    "token_type",
                    format!("{path}.type"),
                    format!("unknown token type {}", token.token_type),
                ));
            }
            if !matches!(
                token.status.as_str(),
                "draft" | "proposed" | "approved" | "deprecated"
            ) {
                issues.push(IrIssue::blocker(
                    "token_status",
                    format!("{path}.status"),
                    format!("unknown token status {}", token.status),
                ));
            }
        }
        for (index, token) in doc.tokens.iter().enumerate() {
            if let Some(alias) = &token.alias_ref {
                let path = format!("tokens[{index}].alias_ref");
                match token_ids.get(alias.as_str()) {
                    None => issues.push(IrIssue::blocker(
                        "alias_missing",
                        path,
                        format!("alias target {alias} does not exist"),
                    )),
                    Some(target) if target.token_type != token.token_type => {
                        issues.push(IrIssue::blocker(
                            "alias_type",
                            path,
                            format!(
                                "alias target {alias} has type {} but the token is {}",
                                target.token_type, token.token_type
                            ),
                        ))
                    }
                    Some(_) => {}
                }
            }
        }
        // Alias cycles.
        let aliases: BTreeMap<&str, &str> = doc
            .tokens
            .iter()
            .filter_map(|t| t.alias_ref.as_deref().map(|a| (t.token_id.as_str(), a)))
            .collect();
        for token in &doc.tokens {
            let mut seen: HashSet<&str> = HashSet::new();
            let mut cursor = token.token_id.as_str();
            while let Some(next) = aliases.get(cursor) {
                if !seen.insert(cursor) {
                    issues.push(IrIssue::blocker(
                        "alias_cycle",
                        format!("tokens.{}", token.token_id),
                        format!("alias cycle through {}", token.token_id),
                    ));
                    break;
                }
                cursor = next;
            }
        }

        // Components: unique ids, acyclic component references inside their own subtree.
        let mut component_ids: HashSet<&str> = HashSet::new();
        for (index, component) in doc.components.iter().enumerate() {
            let path = format!("components[{index}]");
            if !valid_id(&component.component_id) {
                issues.push(IrIssue::blocker(
                    "invalid_id",
                    format!("{path}.component_id"),
                    "invalid component id",
                ));
            }
            if !component_ids.insert(component.component_id.as_str()) {
                issues.push(IrIssue::blocker(
                    "duplicate_id",
                    format!("{path}.component_id"),
                    format!("duplicate component id {}", component.component_id),
                ));
            }
        }
        // A component that instantiates itself, directly or through its subtree, is a cycle.
        for component in &doc.components {
            let mut stack = vec![(&component.root_node, component.component_id.clone())];
            let mut seen: HashSet<&str> = HashSet::new();
            while let Some((node, owner)) = stack.pop() {
                if !seen.insert(node.node_id.as_str()) {
                    issues.push(IrIssue::blocker(
                        "tree_cycle",
                        format!("components.{owner}.{}", node.node_id),
                        "component subtree revisits a node",
                    ));
                    break;
                }
                if let Some(reference) = &node.component_ref {
                    if reference == &component.component_id {
                        issues.push(IrIssue::blocker(
                            "component_cycle",
                            format!("components.{owner}.{}", node.node_id),
                            format!("component {reference} instantiates itself"),
                        ));
                    }
                }
                for child in &node.children {
                    stack.push((child, owner.clone()));
                }
            }
        }

        // Pages: unique page ids and globally unique node ids.
        let mut page_ids: HashSet<&str> = HashSet::new();
        let mut node_ids: HashMap<String, String> = HashMap::new();
        let mut interactions: Vec<(String, Interaction)> = Vec::new();
        for (index, page) in doc.pages.iter().enumerate() {
            let path = format!("pages[{index}]");
            if !valid_id(&page.page_id) {
                issues.push(IrIssue::blocker(
                    "invalid_id",
                    format!("{path}.page_id"),
                    "invalid page id",
                ));
            }
            if !page_ids.insert(page.page_id.as_str()) {
                issues.push(IrIssue::blocker(
                    "duplicate_id",
                    format!("{path}.page_id"),
                    format!("duplicate page id {}", page.page_id),
                ));
            }
            if page.platform.trim().is_empty() {
                issues.push(IrIssue::blocker(
                    "platform",
                    format!("{path}.platform"),
                    "page must declare a platform",
                ));
            }
            if !doc.platform_targets.iter().any(|p| p == &page.platform) {
                issues.push(IrIssue::blocker(
                    "platform",
                    format!("{path}.platform"),
                    format!("page platform {} is not a declared target", page.platform),
                ));
            }
            for (field, value) in [
                (format!("{path}.viewport.width"), page.viewport.width),
                (format!("{path}.viewport.height"), page.viewport.height),
            ] {
                if !finite(value) || value <= 0.0 {
                    issues.push(IrIssue::blocker(
                        "geometry",
                        field,
                        "viewport must be finite and positive",
                    ));
                }
            }
            walk_node(
                &page.root,
                &format!("{path}.root"),
                &mut |node, node_path| {
                    if !valid_id(&node.node_id) {
                        issues.push(IrIssue::blocker(
                            "invalid_id",
                            format!("{node_path}.node_id"),
                            "invalid node id",
                        ));
                    }
                    if let Some(previous) =
                        node_ids.insert(node.node_id.clone(), node_path.to_string())
                    {
                        issues.push(IrIssue::blocker(
                            "duplicate_id",
                            format!("{node_path}.node_id"),
                            format!("node id {} already used at {previous}", node.node_id),
                        ));
                    }
                    let geometry = &node.geometry;
                    for (field, value) in [
                        ("x", geometry.x),
                        ("y", geometry.y),
                        ("width", geometry.width),
                        ("height", geometry.height),
                    ] {
                        if !finite(value) {
                            issues.push(IrIssue::blocker(
                                "geometry",
                                format!("{node_path}.geometry.{field}"),
                                "geometry must be finite",
                            ));
                        }
                    }
                    if geometry.width < 0.0 || geometry.height < 0.0 {
                        issues.push(IrIssue::blocker(
                            "geometry",
                            format!("{node_path}.geometry"),
                            "width and height must be non-negative",
                        ));
                    }
                    if let Some(opacity) = node.style.as_ref().and_then(|s| s.opacity) {
                        if !finite(opacity) || !(0.0..=1.0).contains(&opacity) {
                            issues.push(IrIssue::blocker(
                                "style",
                                format!("{node_path}.style.opacity"),
                                "opacity must be within 0..=1",
                            ));
                        }
                    }
                    for (style_path, value) in token_refs(&node.style) {
                        let reference = value.as_str().unwrap_or_default();
                        match doc.tokens.iter().find(|t| t.token_id == reference) {
                            None => issues.push(IrIssue::blocker(
                                "token_ref",
                                format!("{node_path}.{style_path}"),
                                format!("token {reference} does not exist"),
                            )),
                            Some(token) => {
                                let expected = expected_token_type(&style_path);
                                if token.token_type != expected {
                                    issues.push(IrIssue::blocker(
                                        "token_type",
                                        format!("{node_path}.{style_path}"),
                                        format!(
                                        "token {reference} is {} but {style_path} needs {expected}",
                                        token.token_type
                                    ),
                                    ));
                                }
                            }
                        }
                    }
                    if node.kind == NodeKind::Text && node.text_content.is_none() {
                        issues.push(IrIssue::warning(
                            "text_content",
                            format!("{node_path}.text_content"),
                            "text node has no text content",
                        ));
                    }
                    for (state_index, state) in node.states.iter().enumerate() {
                        if state.state.trim().is_empty() {
                            issues.push(IrIssue::blocker(
                                "state",
                                format!("{node_path}.states[{state_index}]"),
                                "state name is required",
                            ));
                        }
                    }
                    for interaction in &node.interactions {
                        interactions.push((node_path.to_string(), interaction.clone()));
                    }
                    if let Some(motion) = &node.motion {
                        if motion.evidence_status != EvidenceStatus::Observed
                            && motion.confidence.is_none()
                        {
                            issues.push(IrIssue::blocker(
                                "motion_confidence",
                                format!("{node_path}.motion"),
                                "inferred or unknown motion must carry a confidence",
                            ));
                        }
                    }
                },
            );
        }

        // Interaction references resolve inside the document.
        let mut interaction_ids: HashSet<&str> = HashSet::new();
        for (owner, interaction) in &interactions {
            let path = format!("{owner}.interactions.{}", interaction.interaction_id);
            if !valid_id(&interaction.interaction_id) {
                issues.push(IrIssue::blocker(
                    "invalid_id",
                    format!("{path}.interaction_id"),
                    "invalid interaction id",
                ));
            }
            if !interaction_ids.insert(interaction.interaction_id.as_str()) {
                issues.push(IrIssue::blocker(
                    "duplicate_id",
                    format!("{path}.interaction_id"),
                    format!("duplicate interaction id {}", interaction.interaction_id),
                ));
            }
            if let Some(page) = &interaction.target_page_id {
                if !page_ids.contains(page.as_str()) {
                    issues.push(IrIssue::blocker(
                        "interaction_target",
                        format!("{path}.target_page_id"),
                        format!("target page {page} does not exist"),
                    ));
                }
            }
            if let Some(node) = &interaction.target_node_id {
                if !node_ids.contains_key(node.as_str()) {
                    issues.push(IrIssue::blocker(
                        "interaction_target",
                        format!("{path}.target_node_id"),
                        format!("target node {node} does not exist"),
                    ));
                }
            }
            if interaction.action == Action::Navigate && interaction.target_page_id.is_none() {
                issues.push(IrIssue::blocker(
                    "interaction_target",
                    path.clone(),
                    "navigate requires a target page",
                ));
            }
            if interaction.action == Action::SetState && interaction.target_state.is_none() {
                issues.push(IrIssue::blocker(
                    "interaction_target",
                    path,
                    "set_state requires a target state",
                ));
            }
        }

        // A page that is not one of the declared platform targets gets no fallback silently.
        for page in &doc.pages {
            if !doc.platform_targets.iter().any(|t| t == &page.platform) {
                issues.push(IrIssue::warning(
                    "platform_unused",
                    format!("pages.{}", page.page_id),
                    "platform has no target declaration",
                ));
            }
        }
        issues
    }

    pub fn blockers(doc: &DesignIrDocument) -> Vec<IrIssue> {
        Self::validate(doc)
            .into_iter()
            .filter(|i| i.severity == Severity::Blocker)
            .collect()
    }

    pub fn require_valid(doc: &DesignIrDocument) -> Result<Vec<IrIssue>, IrError> {
        let issues = Self::validate(doc);
        match issues.iter().find(|i| i.severity == Severity::Blocker) {
            None => Ok(issues),
            Some(first) => err(format!(
                "{} at {}: {}",
                first.code, first.path, first.message
            )),
        }
    }
}

fn expected_token_type(style_path: &str) -> &'static str {
    if style_path.contains("typography") {
        "typography"
    } else if style_path.contains("radius") {
        "radius"
    } else if style_path.contains("shadow") {
        "shadow"
    } else if style_path.contains("opacity") {
        "opacity"
    } else if style_path.contains("stroke") || style_path.contains("border") {
        "border"
    } else {
        "color"
    }
}

/// Every `{"token_ref": ...}` paint in a style, with the style path that holds it.
fn token_refs(style: &Option<Style>) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    let Some(style) = style else { return found };
    let collect = |path: &str, value: &Value, found: &mut Vec<(String, Value)>| {
        if let Some(reference) = value.get("token_ref") {
            found.push((path.to_string(), reference.clone()));
        }
    };
    if let Some(fill) = &style.fill {
        collect("style.fill", fill, &mut found);
    }
    if let Some(stroke) = &style.stroke {
        collect(
            "style.stroke.paint",
            stroke.get("paint").unwrap_or(stroke),
            &mut found,
        );
    }
    if let Some(radius) = &style.radius {
        collect("style.radius", radius, &mut found);
    }
    for (index, shadow) in style.shadow.iter().flatten().enumerate() {
        if let Some(color) = shadow.get("color") {
            collect(&format!("style.shadow[{index}].color"), color, &mut found);
        }
    }
    found
}

/// Recursively rebuilt JSON with sorted object keys and normalized numbers, so the hash does not
/// depend on input key order or float formatting.
pub fn canonical_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut sorted: Vec<(&String, &Value)> = map.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            let mut out = Map::new();
            for (key, inner) in sorted {
                out.insert(key.clone(), canonical_json(inner));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical_json).collect()),
        Value::Number(number) => {
            // Whole floats collapse to integers so `700.0` and `700` hash alike, while integer
            // fields keep the shape they are deserialized back into.
            if number.is_i64() || number.is_u64() {
                return value.clone();
            }
            match number.as_f64() {
                Some(f) if f.fract() == 0.0 && f.abs() < 9.0e15 => {
                    Value::Number(serde_json::Number::from(f as i64))
                }
                Some(f) => serde_json::Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or_else(|| value.clone()),
                None => value.clone(),
            }
        }
        other => other.clone(),
    }
}

pub fn canonical_string(value: &Value) -> Result<String, IrError> {
    serde_json::to_string(&canonical_json(value)).map_err(|e| IrError(e.to_string()))
}

pub fn content_hash(doc: &DesignIrDocument) -> Result<String, IrError> {
    let value = serde_json::to_value(doc).map_err(|e| IrError(e.to_string()))?;
    let canonical = canonical_string(&value)?;
    let mut hasher = Sha256::new();
    hasher.update(canonical.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    Ok(out)
}

pub struct IrRecord {
    pub id: String,
    pub project_id: String,
    pub version: u32,
    pub schema_version: String,
    pub content_hash: String,
    pub status: IrStatus,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub document: DesignIrDocument,
}

/// Persistence over the existing `design_ir_documents` table: the IR is stored as the Workbench's
/// own versioned document; Penpot truth stays a reference (`design_baselines.penpot_snapshot_hash`).
pub struct IrStore<'a> {
    conn: &'a rusqlite::Connection,
}

impl<'a> IrStore<'a> {
    pub fn new(conn: &'a rusqlite::Connection) -> Self {
        Self { conn }
    }

    /// Stores a validated document as the next version of its project.
    pub fn insert(&self, doc: &DesignIrDocument) -> Result<IrRecord, IrError> {
        IrValidator::require_valid(doc)?;
        let hash = content_hash(doc)?;
        let latest: u32 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM design_ir_documents WHERE project_id=?1",
                params![doc.project_id],
                |row| Ok(row.get::<_, i64>(0)? as u32),
            )
            .map_err(|e| IrError(e.to_string()))?;
        if doc.version <= latest {
            return err(format!(
                "version {} must be greater than the stored version {latest}",
                doc.version
            ));
        }
        let duplicate: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM design_ir_documents WHERE project_id=?1 AND content_hash=?2",
                params![doc.project_id, hash],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| IrError(e.to_string()))?;
        if let Some(id) = duplicate {
            return err(format!("identical content already stored as {id}"));
        }
        let json = serde_json::to_string(&canonical_json(
            &serde_json::to_value(doc).map_err(|e| IrError(e.to_string()))?,
        ))
        .map_err(|e| IrError(e.to_string()))?;
        self.conn
            .execute(
                "INSERT INTO design_ir_documents(id, project_id, version, schema_version, content_hash,
                    document_json, status, created_by, created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    doc.document_id,
                    doc.project_id,
                    doc.version as i64,
                    doc.schema_version,
                    hash,
                    json,
                    doc.status.as_str(),
                    doc.created_by,
                    doc.created_at.to_rfc3339(),
                ],
            )
            .map_err(|e| IrError(e.to_string()))?;
        Ok(IrRecord {
            id: doc.document_id.clone(),
            project_id: doc.project_id.clone(),
            version: doc.version,
            schema_version: doc.schema_version.clone(),
            content_hash: hash,
            status: doc.status,
            created_by: doc.created_by.clone(),
            created_at: doc.created_at,
            document: doc.clone(),
        })
    }

    pub fn get(&self, project_id: &str, version: u32) -> Result<Option<IrRecord>, IrError> {
        let row = self
            .conn
            .query_row(
                "SELECT id, project_id, version, schema_version, content_hash, document_json,
                        status, created_by, created_at
                 FROM design_ir_documents WHERE project_id=?1 AND version=?2",
                params![project_id, version as i64],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)? as u32,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, String>(7)?,
                        row.get::<_, String>(8)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| IrError(e.to_string()))?;
        let Some((
            id,
            project_id,
            version,
            schema_version,
            hash,
            json,
            status,
            created_by,
            created_at,
        )) = row
        else {
            return Ok(None);
        };
        let document: DesignIrDocument =
            serde_json::from_str(&json).map_err(|e| IrError(e.to_string()))?;
        let recomputed = content_hash(&document)?;
        if recomputed != hash {
            return err(format!(
                "stored hash {hash} does not match content {recomputed}"
            ));
        }
        Ok(Some(IrRecord {
            id,
            project_id,
            version,
            schema_version,
            content_hash: hash,
            status: IrStatus::parse(&status)?,
            created_by,
            created_at: DateTime::parse_from_rfc3339(&created_at)
                .map_err(|e| IrError(e.to_string()))?
                .with_timezone(&Utc),
            document,
        }))
    }

    pub fn latest(&self, project_id: &str) -> Result<Option<IrRecord>, IrError> {
        let version: Option<i64> = self
            .conn
            .query_row(
                "SELECT MAX(version) FROM design_ir_documents WHERE project_id=?1",
                params![project_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| IrError(e.to_string()))?
            .flatten();
        match version {
            None => Ok(None),
            Some(v) => self.get(project_id, v as u32),
        }
    }

    /// A design baseline records the IR reference and the Penpot snapshot hash, never the Penpot
    /// document itself.
    pub fn record_baseline(
        &self,
        baseline_id: &str,
        project_id: &str,
        ir_document_id: &str,
        penpot_link_id: Option<&str>,
        penpot_snapshot_hash: Option<&str>,
        approved_by: &str,
        now: DateTime<Utc>,
    ) -> Result<(), IrError> {
        if !valid_id(baseline_id) || !valid_id(project_id) || !valid_id(ir_document_id) {
            return err("baseline, project and IR document ids must be valid");
        }
        if let Some(hash) = penpot_snapshot_hash {
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return err("penpot snapshot hash must be a 64 character hex digest");
            }
        }
        self.conn
            .execute(
                "UPDATE design_baselines SET status='superseded' WHERE project_id=?1 AND status='active'",
                params![project_id],
            )
            .map_err(|e| IrError(e.to_string()))?;
        self.conn
            .execute(
                "INSERT INTO design_baselines(id, project_id, design_ir_document_id, penpot_link_id,
                    penpot_snapshot_hash, handoff_version, approved_by, approved_at, status, created_at)
                 VALUES (?1,?2,?3,?4,?5,NULL,?6,?7,'active',?7)",
                params![
                    baseline_id,
                    project_id,
                    ir_document_id,
                    penpot_link_id,
                    penpot_snapshot_hash,
                    approved_by,
                    now.to_rfc3339()
                ],
            )
            .map_err(|e| IrError(e.to_string()))?;
        Ok(())
    }
}
