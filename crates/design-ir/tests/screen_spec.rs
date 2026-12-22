//! Phase 4 P4-04: multi-page Screen Spec fixtures, interaction graph and accessibility fields.
use di_design_ir::{
    build_screen_specs, Action, DesignIrDocument, Geometry, Node, NodeKind, Page, Trigger, Viewport,
};

fn example_document() -> DesignIrDocument {
    let raw =
        std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(
            "../../docs/design-intelligence-workbench/examples/design-ir-minimal.example.json",
        ))
        .unwrap();
    serde_json::from_str(&raw).unwrap()
}

fn text_node(id: &str) -> Node {
    Node {
        node_id: id.into(),
        kind: NodeKind::Text,
        name: id.into(),
        geometry: Geometry {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 20.0,
            rotation_deg: None,
            clip_content: None,
        },
        layout: None,
        style: None,
        text_content: Some(id.into()),
        asset_ref: None,
        component_ref: None,
        variant: None,
        accessibility: None,
        states: vec![],
        interactions: vec![],
        motion: None,
        provenance: None,
        children: vec![],
    }
}

fn document() -> DesignIrDocument {
    let mut doc = example_document();
    doc.version = 1;
    doc.pages[0].root.children.push(text_node("extra-text"));
    doc
}

fn page_with_required_states(doc: &DesignIrDocument, page_id: &str, platform: &str) -> Page {
    let mut page = doc.pages[0].clone();
    page.page_id = page_id.into();
    page.name = page_id.into();
    page.platform = platform.into();
    page.viewport = Viewport {
        width: doc.canvas.reference_viewport.width,
        height: doc.canvas.reference_viewport.height,
        device_scale: None,
    };
    page.root.node_id = format!("root-{page_id}");
    page.root.states = ["loading", "empty", "error", "permission"]
        .iter()
        .map(|state| di_design_ir::NodeState {
            state: (*state).to_string(),
            style_overrides: None,
            visible: None,
        })
        .collect();
    for (index, child) in page.root.children.iter_mut().enumerate() {
        child.node_id = format!("{page_id}-node-{index}");
    }
    page
}

#[test]
fn screen_specs_cover_required_states_and_platforms() {
    let doc = document();
    let set = build_screen_specs(&doc);
    assert!(set.blockers().any(|i| i.code == "states_missing"));
    assert!(set.blockers().any(|i| i.code == "platform_missing"));
    assert_eq!(set.screens.len(), 1);

    let mut complete = doc;
    complete.pages[0].root.states = ["loading", "empty", "error", "permission"]
        .iter()
        .map(|state| di_design_ir::NodeState {
            state: (*state).to_string(),
            style_overrides: None,
            visible: None,
        })
        .collect();
    let mut android = complete.pages[0].clone();
    android.page_id = "page-dashboard-android".into();
    android.platform = "android".into();
    android.root.node_id = "root-android".into();
    android.root.children[0].node_id = "title-android".into();
    android.root.children[1].node_id = "extra-text-android".into();
    complete.pages.push(android);

    let set = build_screen_specs(&complete);
    assert_eq!(set.blockers().count(), 0, "{:?}", set.issues);
    assert_eq!(set.screens.len(), 2);
    assert_eq!(set.screen("page-dashboard").unwrap().platform, "ios");
    assert_eq!(
        set.screen("page-dashboard-android").unwrap().platform,
        "android"
    );
    let ios = set.screen("page-dashboard").unwrap();
    assert_eq!(ios.states.len(), 4);
    assert!(ios
        .platform_capabilities
        .get("safe_area")
        .map(|v| v == "available")
        .unwrap_or(false));
    assert!(!set
        .screen("page-dashboard-android")
        .unwrap()
        .platform_capabilities
        .contains_key("safe_area"));
}

#[test]
fn screen_spec_interactions_and_accessibility_are_resolved() {
    let mut doc = document();
    doc.pages[0].root.states = ["loading", "empty", "error", "permission"]
        .iter()
        .map(|state| di_design_ir::NodeState {
            state: (*state).to_string(),
            style_overrides: None,
            visible: None,
        })
        .collect();
    let mut second = doc.pages[0].clone();
    second.page_id = "page-detail".into();
    second.name = "Detail".into();
    second.root.node_id = "root-detail".into();
    doc.pages.push(second);
    doc.pages[0].root.children[0].accessibility = Some(di_design_ir::Accessibility {
        role: Some("button".into()),
        label: Some("Open detail".into()),
        hint: Some("Shows the record".into()),
        decorative: None,
    });
    doc.pages[0].root.children[0].interactions = vec![di_design_ir::Interaction {
        interaction_id: "int-open".into(),
        trigger: Trigger::Tap,
        action: Action::Navigate,
        target_page_id: Some("page-detail".into()),
        target_node_id: Some("root-detail".into()),
        target_state: None,
        platforms: Some(vec!["ios".into()]),
        motion_ref: None,
    }];
    doc.pages[0].root.children[0].motion = Some(di_design_ir::Motion {
        motion_type: "slide".into(),
        duration_ms: Some(250),
        delay_ms: None,
        easing: Some("ease_out".into()),
        reduced_motion_behavior: Some("respect_system".into()),
        evidence_status: di_design_ir::EvidenceStatus::Inferred,
        confidence: Some(0.4),
    });

    let set = build_screen_specs(&doc);
    let screen = set.screen("page-dashboard").unwrap();
    let interaction = &screen.interactions[0];
    assert_eq!(interaction.source_node_id, "title-dashboard");
    assert_eq!(interaction.target_page_id.as_deref(), Some("page-detail"));
    assert_eq!(interaction.target_node_id.as_deref(), Some("root-detail"));
    assert_eq!(
        interaction.evidence_status,
        di_design_ir::EvidenceStatus::Inferred
    );
    assert_eq!(interaction.confidence, Some(0.4));
    let a11y = &screen.accessibility[0];
    assert_eq!(a11y.role.as_deref(), Some("button"));
    assert_eq!(a11y.label.as_deref(), Some("Open detail"));
    assert!(!a11y.decorative);
}

#[test]
fn missing_assets_fonts_and_platform_capabilities_are_reported() {
    let mut doc = document();
    doc.pages[0].root.states = ["loading", "empty", "error", "permission"]
        .iter()
        .map(|state| di_design_ir::NodeState {
            state: (*state).to_string(),
            style_overrides: None,
            visible: None,
        })
        .collect();
    let mut android = page_with_required_states(&doc, "page-dashboard-android", "android");
    // A viewport that differs from the canvas reference is responsive intent, not a copy.
    android.viewport.width = doc.canvas.reference_viewport.width + 40.0;
    doc.pages.push(android);

    // An asset the document never declares, and a font no typography token names.
    // An image whose asset was never captured.
    let mut image = text_node("hero-image");
    image.kind = NodeKind::Image;
    image.asset_ref = None;
    let mut styled = text_node("headline");
    styled.style = Some(di_design_ir::Style {
        fill: None,
        stroke: None,
        radius: None,
        shadow: None,
        opacity: None,
        typography: Some(di_design_ir::Typography {
            font_family: "Inter".into(),
            font_size: 16.0,
            font_weight: Some(600),
            line_height: Some(24.0),
            letter_spacing: None,
            text_align: None,
            decoration: None,
        }),
        effects: None,
    });
    doc.pages[0].root.children.push(image);
    doc.pages[0].root.children.push(styled);

    // A page on a platform with no declared capability profile.
    let web = page_with_required_states(&doc, "page-dashboard-web", "web");
    doc.pages.push(web);

    let set = build_screen_specs(&doc);
    let codes: Vec<&str> = set.issues.iter().map(|i| i.code.as_str()).collect();
    // Missing assets and fonts are reported rather than silently dropped.
    assert!(codes.contains(&"asset_ref"), "{codes:?}");
    assert!(codes.contains(&"font_untracked"), "{codes:?}");
    assert!(codes.contains(&"responsive_intent"), "{codes:?}");
    assert!(codes.contains(&"platform_capability"), "{codes:?}");

    // The screen keeps its own issues so one page can be read alone.
    let ios = set.screen("page-dashboard").unwrap();
    assert!(ios.issues.iter().any(|i| i.code == "font_untracked"));
    assert!(ios
        .issues
        .iter()
        .all(|i| i.path.starts_with("pages.page-dashboard")));
}
