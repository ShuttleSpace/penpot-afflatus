---
name: design-to-code
description: Produce implementation-ready handoff material from an approved Penpot design.
---

# Design to Code

## Shared quality rules

This Skill must also follow `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`. For design/UI output, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md`, `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`, and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md` as applicable. For code/handoff work, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md` and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. Do not create a separate or conflicting quality standard inside this Skill.


## Preconditions

- Penpot design is approved.
- Open Review Issues are listed.
- Target platform and implementation stack are known or explicitly marked as assumptions.

## Workflow

1. Inspect Penpot pages, components, variants, styles and prototype links.
2. Produce screen specifications and component inventory.
3. Export semantic design tokens.
4. Describe interactions as state transitions, including loading/empty/error/success.
5. Describe motion separately where prototype fidelity is limited.
6. Link screenshots to source Penpot page and version.
7. Package the handoff with an asset manifest and unresolved questions.

## Output

- `DESIGN.md`
- `design-tokens.json`
- `screen-specs/*.md`
- `component-inventory.md`
- `interaction-map.json`
- `motion-spec.md`
- `assets/manifest.json`

## Rules

- Never infer hidden behavior from a static screenshot without labeling it as an assumption.
- Do not hardcode colors or spacing when a named token exists.
- Do not replace real data requirements with decorative fake charts.
- Keep implementation notes separate from design observations.

---

# V6 Agent Kit Contract

Purpose: Translate approved Handoff into a coding plan and implementation feedback.

## Required input contract
["handoff_ref", "repository_context_ref", "platform_targets"]

## Output contract
["implementation_plan", "component_mapping", "gaps", "test_plan", "verification_report"]

## Capability allowlist (maximum; runtime grant still required)
handoff.read, design_baseline.read, component_contract.read, asset.read

## Mutating tools
None; read-only.

## Approval boundary
Coding Agent owns repository edits; must not mutate Penpot or approved baseline.

## Failure behavior
- Missing capability or denied resource: stop; report `FORBIDDEN` / `POLICY_BLOCKED`; do not retry with a broader tool.
- Missing or stale evidence: mark unknown and request review; do not fabricate.
- Idempotency conflict: preserve original operation and report `IDEMPOTENCY_KEY_REUSED`.
- Penpot divergence: set `needs_reconciliation`; do not auto-force.
- Partial output: return explicit incomplete status and unresolved refs.

## Persistence boundary
Persist only explicit project artifacts, decisions, checkpoints, task outputs and audit events. Do not persist hidden reasoning or full conversation transcripts.

