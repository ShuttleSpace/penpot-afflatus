# Design IR Specification — V1 contract

## Purpose and ownership
Design IR is the Workbench-owned, versioned, platform-neutral description of intended UI structure, tokens, component contracts, states and interactions. It is not a copy of the Penpot file format and is not authoritative over the actual Penpot document. Penpot remains the editable design source; IR records desired design state and approved baseline linkage.

## Document envelope
`DesignIrDocumentDto` contains `schema_version`, `document_id`, `project_id`, `version`, `title`, `platform_targets`, `canvas`, `tokens`, `components`, `pages`, `evidence_refs`, `decision_refs`, `source_provenance`, `created_at`, `created_by`, and `status`. `content_hash` is SHA-256 over canonical JSON excluding volatile timestamps/status; canonical serialization uses UTF-8, sorted object keys, normalized numbers and stable array order.

## Coordinate and layout model
- Logical units are CSS-like design pixels (`dp`-equivalent logical units), not device pixels. The document declares `unit = logical_px` and a reference viewport per page.
- Origin is top-left; x increases right; y increases down. Rotation is clockwise degrees. Width/height must be non-negative; frames/components require positive dimensions.
- Bounding boxes emitted by image analysis must declare coordinate space and conversion metadata. Never silently mix normalized 0..1, source pixel, and logical IR coordinates.
- Layout modes: `absolute`, `stack`, `grid`. Layout owns direction, gap, padding, alignment, distribution, wrapping and sizing behavior. Unsupported target capabilities are recorded, never silently approximated without a warning.
- Responsive variants are explicit per breakpoint/platform; do not infer breakpoints from screenshots without marking them as hypotheses.

## Node kinds
`frame`, `group`, `rectangle`, `ellipse`, `path`, `text`, `image`, `component_instance`, `slot`. Nodes have stable IDs within document, a semantic name, geometry, layout, style, accessibility, provenance, optional states/interactions and recursive children. `slot` is a placeholder only and must be bound before handoff approval if required by a component.

## Style model
- Colors, typography, spacing, radius, border, shadow and opacity are token-addressable.
- A style value can be literal or token reference; project-approved direction should prefer token references.
- Token aliases are supported; cycles are invalid. Token values include type, value, description, source evidence and status (`draft/proposed/approved/deprecated`).
- Typography uses family, weight, size, line height, letter spacing, alignment and decoration; missing font availability is a validation warning/blocker based on platform target.

## Components
A component definition has `component_id`, name, category, root node, variants, exposed properties, slots, supported platforms, usage rules and evidence references. Component instances refer to a component definition and provide typed property values and variant selection. Duplicate names are allowed; IDs must be unique. Dependency graph must be acyclic.

## States and interactions
- States are explicit (`default`, `pressed`, `focused`, `disabled`, `loading`, `empty`, `error`, `success`, `selected`, `expanded`, custom). State definitions can override a whitelist of visual properties.
- Interactions describe trigger, source node, target page/node/state, action, guards and expected outcome. Supported triggers include tap, long_press, hover, focus, submit, dismiss and system_event. Platform-specific triggers are declared with platform scope.
- Motion is a separate descriptor: type, duration_ms, easing, delay_ms, direction, reduced_motion_behavior and evidence/confidence. Estimated motion must remain `inferred`, never `observed` unless supported by actual video/interaction evidence.
- No executable scripts, expressions, arbitrary URLs or plugin code are allowed in IR. Actions are enums and typed data.

## Provenance and confidence
Every nontrivial design decision, observation or imported source-derived element can carry `evidence_refs`, `decision_refs`, `source_policy_refs`, `confidence`, and `verification_status`. IR cannot override a revoked or expired source policy. The validator checks provenance availability and policy eligibility before generating a Penpot ChangeSet or Handoff.

## Editing and merge semantics
- Nodes use stable IDs and a version hash. Update operations specify expected prior node hash and a field-level patch.
- A three-way merge compares `base IR`, `current IR`, and `proposed IR`. Disjoint field changes can merge; edits to the same field, deleted/changed parents, component contract changes and layout reparenting conflict.
- Human-edited Penpot nodes are protected by mapping ownership (`engine_managed`, `human_managed`, `shared_with_review`). Default is `human_managed` for unrecognized nodes. Never overwrite unknown nodes.
- Localized regeneration is limited to selected node/page/component refs. Parent or sibling layout side effects are included in preview and approval summary.

## Validation invariants
1. Unique `document_id`, page IDs, node IDs, component IDs and token IDs within their scopes.
2. Exactly one root frame per page; no node cycles; no duplicate child assignment.
3. Page and component tree depth / node count bounded by configurable safe limits.
4. Geometry finite; size positive for visual nodes; coordinate space declared.
5. Token refs resolve; token type matches consumer; alias graph acyclic.
6. Component refs resolve; variant/property values match declared schema; component dependency graph acyclic.
7. Interaction source/target refs resolve; cross-page targets exist; state names exist.
8. No executable string values in action fields; URLs only where typed asset/reference schema explicitly permits.
9. Evidence and rights policy are valid for any persisted/exported reference asset.
10. Every Penpot update is representable as an allowlisted typed Operation or marked unsupported; no silent flattening.

## MVP feature subset
Frames/groups, rectangles/ellipses, text, images, component instances, basic stack/absolute layouts, design tokens, page state variants, tap/navigation interactions, and basic transitions. Complex path editing, nested auto-layout edge cases, rich prototype conditionals, variable modes, advanced animation timelines and Penpot-only metadata remain capability-gated.
