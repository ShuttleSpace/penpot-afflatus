# Design IR → Penpot Capability Mapping

| IR element | Penpot target | Strategy | Gate / behavior |
|---|---|---|---|
| Document | File | link existing or create via supported API | never clone entire file model locally |
| Page | Page | create/inspect/rename if capability exists | exact capability probe required |
| Frame / Group | Frame / Group | typed create + geometry/layout properties | layout fidelity verified by read-back |
| Rectangle / Ellipse | Shape | typed primitive operation | supported properties only |
| Path | Vector shape | only if tested path payload accepted | otherwise `unsupported_feature` |
| Text | Text node | font, content, style, bounds | missing font surfaced as warning/blocker |
| Image | Image fill/asset | upload only if binary persistence/export rights allow | reference-only source must not be copied |
| Component definition | Component | create/inspect component when API supports | fallback to non-component only with user approval and warning |
| Component instance | Instance | typed instance + variant/property mapping | variant/property capability probe |
| Token | Variable/style | map to Penpot variables/styles if supported | keep IR token; do not flatten silently |
| Stack/Grid layout | Flex/grid/constraints | capability-specific mapping | no silent conversion to absolute positions |
| State variant | Component variant / prototype state | typed mapping if supported | unsupported state remains explicit in IR |
| Interaction | Prototype interaction | map supported trigger/action | report partial support, do not claim prototype parity |
| Motion | Transition/prototype animation | map only tested duration/easing subset | advanced motion stays handoff spec |
| Accessibility | Node metadata / handoff | use supported metadata or export contract | missing Penpot support does not drop field |

## Apply algorithm
1. Read runtime capabilities and store timestamped snapshot.
2. Inspect the target file/page and produce an immutable external snapshot hash.
3. Compare proposed IR with last approved baseline and node mapping; classify `create/update/delete/noop/conflict/unsupported`.
4. Build typed ChangeSet; every operation has stable `operation_id`, target ref, expected prior hash, precondition, expected result and risk.
5. Show complete impacted nodes, parent/sibling side effects, rights and unsupported features.
6. Human approves exact content hash and base snapshot hash.
7. Apply operations sequentially with persisted per-operation state; never hold SQLite transaction during remote call.
8. Read back actual nodes, verify structural and rendered output; persist refs and verification report.
9. If target changed, capability drifted or operations partially applied, mark `needs_reconciliation`; never auto-force.

## Ownership classification
- `engine_managed`: created by Workbench and explicitly marked as such.
- `human_managed`: user-created or unknown node; never overwritten automatically.
- `shared_with_review`: Workbench may propose patch, but approval required and field-level conflict detection applies.

Missing ownership metadata defaults to `human_managed`. Delete operations are high risk and require explicit per-node approval.
