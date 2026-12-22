//! Screen Spec: the per-page handoff view derived from a Design IR document. Multi-page, viewport
//! and state aware, with resolvable interactions, accessibility fields and platform adaptation.
use crate::{
    valid_id, Action, DesignIrDocument, EvidenceStatus, IrIssue, IrValidator, Node, NodeKind,
    Severity,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const REQUIRED_STATES: [&str; 4] = ["loading", "empty", "error", "permission"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenState {
    pub name: String,
    pub node_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenInteraction {
    pub interaction_id: String,
    pub source_node_id: String,
    pub trigger: String,
    pub action: String,
    pub target_page_id: Option<String>,
    pub target_node_id: Option<String>,
    pub target_state: Option<String>,
    pub platforms: Vec<String>,
    pub evidence_status: EvidenceStatus,
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccessibilityEntry {
    pub node_id: String,
    pub role: Option<String>,
    pub label: Option<String>,
    pub hint: Option<String>,
    pub decorative: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenSpec {
    pub page_id: String,
    pub name: String,
    pub platform: String,
    pub viewport_width: f64,
    pub viewport_height: f64,
    pub device_scale: Option<f64>,
    pub states: Vec<ScreenState>,
    pub interactions: Vec<ScreenInteraction>,
    pub accessibility: Vec<AccessibilityEntry>,
    pub asset_refs: Vec<String>,
    pub font_families: Vec<String>,
    pub platform_capabilities: BTreeMap<String, String>,
    pub issues: Vec<SpecIssue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecIssue {
    pub code: String,
    pub severity: String,
    pub path: String,
    pub message: String,
}

impl From<&IrIssue> for SpecIssue {
    fn from(issue: &IrIssue) -> Self {
        Self {
            code: issue.code.to_string(),
            severity: match issue.severity {
                Severity::Blocker => "blocker".into(),
                Severity::Warning => "warning".into(),
            },
            path: issue.path.clone(),
            message: issue.message.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenSpecSet {
    pub document_id: String,
    pub project_id: String,
    pub version: u32,
    pub platform_targets: Vec<String>,
    pub screens: Vec<ScreenSpec>,
    pub issues: Vec<SpecIssue>,
}

impl ScreenSpecSet {
    pub fn blockers(&self) -> impl Iterator<Item = &SpecIssue> {
        self.issues.iter().filter(|i| i.severity == "blocker")
    }
    pub fn screen(&self, page_id: &str) -> Option<&ScreenSpec> {
        self.screens.iter().find(|s| s.page_id == page_id)
    }
}

/// Platform capabilities the handoff declares. A page may state a capability it needs; one that is
/// not declared for its platform becomes a blocker rather than a silent fallback.
pub const DEFAULT_PLATFORMS: [(&str, &[&str]); 2] = [
    (
        "ios",
        &["safe_area", "dynamic_type", "haptics", "share_sheet"],
    ),
    (
        "android",
        &["edge_to_edge", "dynamic_color", "haptics", "share_sheet"],
    ),
];

fn declared_capabilities(platform: &str) -> Vec<&'static str> {
    DEFAULT_PLATFORMS
        .iter()
        .find(|(name, _)| *name == platform)
        .map(|(_, caps)| caps.to_vec())
        .unwrap_or_default()
}

/// Builds the Screen Spec set for a document. Structural IR blockers are carried over as blockers,
/// so a Spec is never produced from an invalid document.
pub fn build_screen_specs(doc: &DesignIrDocument) -> ScreenSpecSet {
    let mut set = ScreenSpecSet {
        document_id: doc.document_id.clone(),
        project_id: doc.project_id.clone(),
        version: doc.version,
        platform_targets: doc.platform_targets.clone(),
        screens: Vec::new(),
        issues: IrValidator::validate(doc)
            .iter()
            .map(SpecIssue::from)
            .collect(),
    };
    let page_ids: HashSet<&str> = doc.pages.iter().map(|p| p.page_id.as_str()).collect();
    let token_fonts: HashSet<&str> = doc
        .tokens
        .iter()
        .filter(|t| t.token_type == "typography")
        .filter_map(|t| {
            t.value
                .get("font_family")
                .and_then(|v| v.as_str())
                .map(|s| s)
        })
        .collect();

    for page in &doc.pages {
        let mut states: Vec<ScreenState> = Vec::new();
        let mut interactions: Vec<ScreenInteraction> = Vec::new();
        let mut accessibility: Vec<AccessibilityEntry> = Vec::new();
        let mut asset_refs: Vec<String> = Vec::new();
        let mut font_families: Vec<String> = Vec::new();
        let mut node_ids: HashSet<String> = HashSet::new();
        let mut stack = vec![(page.root.clone(), format!("pages.{}", page.page_id))];

        while let Some((node, path)) = stack.pop() {
            node_ids.insert(node.node_id.clone());
            for state in &node.states {
                match states.iter_mut().find(|s| s.name == state.state) {
                    Some(existing) => existing.node_ids.push(node.node_id.clone()),
                    None => states.push(ScreenState {
                        name: state.state.clone(),
                        node_ids: vec![node.node_id.clone()],
                    }),
                }
            }
            for interaction in &node.interactions {
                interactions.push(ScreenInteraction {
                    interaction_id: interaction.interaction_id.clone(),
                    source_node_id: node.node_id.clone(),
                    trigger: format!("{:?}", interaction.trigger).to_lowercase(),
                    action: format!("{:?}", interaction.action).to_lowercase(),
                    target_page_id: interaction.target_page_id.clone(),
                    target_node_id: interaction.target_node_id.clone(),
                    target_state: interaction.target_state.clone(),
                    platforms: interaction
                        .platforms
                        .clone()
                        .unwrap_or_else(|| vec![page.platform.clone()]),
                    evidence_status: node
                        .motion
                        .as_ref()
                        .map(|m| m.evidence_status)
                        .unwrap_or(EvidenceStatus::Unknown),
                    confidence: node.motion.as_ref().and_then(|m| m.confidence),
                });
                // Interaction inference must be marked and quantified, never asserted as observed.
                if node.motion.as_ref().map(|m| m.evidence_status) == Some(EvidenceStatus::Inferred)
                    && node.motion.as_ref().and_then(|m| m.confidence).is_none()
                {
                    set.issues.push(SpecIssue {
                        code: "inferred_without_confidence".into(),
                        severity: "blocker".into(),
                        path: format!("{path}.interactions.{}", interaction.interaction_id),
                        message: "an inferred interaction needs a confidence".into(),
                    });
                }
                if interaction.action == Action::Navigate {
                    match &interaction.target_page_id {
                        Some(target) if !page_ids.contains(target.as_str()) => {
                            set.issues.push(SpecIssue {
                                code: "interaction_target".into(),
                                severity: "blocker".into(),
                                path: format!("{path}.interactions.{}", interaction.interaction_id),
                                message: format!("target page {target} does not exist"),
                            })
                        }
                        None => set.issues.push(SpecIssue {
                            code: "interaction_target".into(),
                            severity: "blocker".into(),
                            path: format!("{path}.interactions.{}", interaction.interaction_id),
                            message: "navigate needs a target page".into(),
                        }),
                        Some(_) => {}
                    }
                }
            }
            if let Some(a11y) = &node.accessibility {
                accessibility.push(AccessibilityEntry {
                    node_id: node.node_id.clone(),
                    role: a11y.role.clone(),
                    label: a11y.label.clone(),
                    hint: a11y.hint.clone(),
                    decorative: a11y.decorative.unwrap_or(false),
                });
            }
            if node.kind == NodeKind::Image && node.asset_ref.is_none() {
                set.issues.push(SpecIssue {
                    code: "asset_ref".into(),
                    severity: "blocker".into(),
                    path: format!("{path}.asset_ref"),
                    message: "an image node needs an asset reference".into(),
                });
            }
            if let Some(asset) = &node.asset_ref {
                if !valid_id(asset) {
                    set.issues.push(SpecIssue {
                        code: "asset_ref".into(),
                        severity: "blocker".into(),
                        path: format!("{path}.asset_ref"),
                        message: format!("asset reference {asset} is not a valid id"),
                    });
                }
                asset_refs.push(asset.clone());
            }
            if let Some(typography) = node.style.as_ref().and_then(|s| s.typography.as_ref()) {
                // A font no typography token declares cannot be handed off with its licence.
                if !token_fonts.contains(typography.font_family.as_str())
                    && !font_families.contains(&typography.font_family)
                {
                    set.issues.push(SpecIssue {
                        code: "font_untracked".into(),
                        severity: "warning".into(),
                        path: format!("{path}.style.typography.font_family"),
                        message: format!(
                            "font {} is not declared by a typography token",
                            typography.font_family
                        ),
                    });
                }
                font_families.push(typography.font_family.clone());
            }
            if node.kind == NodeKind::ComponentInstance {
                if let Some(reference) = &node.component_ref {
                    if !doc.components.iter().any(|c| &c.component_id == reference) {
                        set.issues.push(SpecIssue {
                            code: "component_ref".into(),
                            severity: "blocker".into(),
                            path: format!("{path}.component_ref"),
                            message: format!("component {reference} does not exist"),
                        });
                    }
                } else {
                    set.issues.push(SpecIssue {
                        code: "component_ref".into(),
                        severity: "blocker".into(),
                        path: format!("{path}.component_ref"),
                        message: "component instance needs a component_ref".into(),
                    });
                }
            }
            for (index, child) in node.children.into_iter().enumerate() {
                stack.push((child, format!("{path}.children[{index}]")));
            }
        }

        // Required usable states. A page that declares none of them cannot be handed off.
        let declared: HashSet<&str> = states.iter().map(|s| s.name.as_str()).collect();
        let mut missing = Vec::new();
        for required in REQUIRED_STATES {
            if !declared.contains(required) {
                missing.push(required);
            }
        }
        if !missing.is_empty() {
            set.issues.push(SpecIssue {
                code: "states_missing".into(),
                severity: "blocker".into(),
                path: format!("pages.{}", page.page_id),
                message: format!("page lacks states: {}", missing.join(", ")),
            });
        }

        // A viewport that differs from the reference viewport is a responsive intent, not a copy.
        if (page.viewport.width - doc.canvas.reference_viewport.width).abs() > f64::EPSILON
            || (page.viewport.height - doc.canvas.reference_viewport.height).abs() > f64::EPSILON
        {
            set.issues.push(SpecIssue {
                code: "responsive_intent".into(),
                severity: "warning".into(),
                path: format!("pages.{}", page.page_id),
                message: "page viewport differs from the canvas reference viewport".into(),
            });
        }

        let capabilities = declared_capabilities(&page.platform);
        let mut platform_capabilities = BTreeMap::new();
        for cap in &capabilities {
            platform_capabilities.insert((*cap).to_string(), "available".to_string());
        }
        if capabilities.is_empty() {
            set.issues.push(SpecIssue {
                code: "platform_capability".into(),
                severity: "warning".into(),
                path: format!("pages.{}.platform", page.page_id),
                message: format!("no platform capability profile for {}", page.platform),
            });
        }
        for required in required_capabilities(&page.root) {
            if !capabilities.contains(&required.as_str()) {
                set.issues.push(SpecIssue {
                    code: "platform_capability".into(),
                    severity: "blocker".into(),
                    path: format!("pages.{}", page.page_id),
                    message: format!(
                        "platform {} does not declare capability {required}",
                        page.platform
                    ),
                });
                platform_capabilities.insert(required, "unsupported".into());
            }
        }

        asset_refs.sort();
        asset_refs.dedup();
        font_families.sort();
        font_families.dedup();
        states.sort_by(|a, b| a.name.cmp(&b.name));

        set.screens.push(ScreenSpec {
            page_id: page.page_id.clone(),
            name: page.name.clone(),
            platform: page.platform.clone(),
            viewport_width: page.viewport.width,
            viewport_height: page.viewport.height,
            device_scale: page.viewport.device_scale,
            states,
            interactions,
            accessibility,
            asset_refs,
            font_families,
            platform_capabilities,
            issues: Vec::new(),
        });
    }

    // A target platform with no page is an unfulfilled platform adaptation.
    for target in &doc.platform_targets {
        if !set.screens.iter().any(|s| &s.platform == target) {
            set.issues.push(SpecIssue {
                code: "platform_missing".into(),
                severity: "blocker".into(),
                path: "platform_targets".into(),
                message: format!("no page targets {target}"),
            });
        }
    }

    // Per-screen issues, so a caller can read one page without the whole document.
    let all = set.issues.clone();
    for screen in &mut set.screens {
        let prefix = format!("pages.{}", screen.page_id);
        screen.issues = all
            .iter()
            .filter(|i| i.path.starts_with(&prefix))
            .cloned()
            .collect();
    }
    set
}

/// Capabilities a subtree declares through its node kinds and interactions.
fn required_capabilities(root: &Node) -> Vec<String> {
    let mut found = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(node) = stack.pop() {
        if node.accessibility.is_some() || node.states.iter().any(|s| s.state == "pressed") {
            found.push("haptics".to_string());
        }
        for interaction in &node.interactions {
            if interaction.action == Action::OpenOverlay {
                found.push("share_sheet".to_string());
            }
        }
        stack.extend(node.children);
    }
    found.sort();
    found.dedup();
    found
}
