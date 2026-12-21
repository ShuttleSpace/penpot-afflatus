---
name: anti-ai-design
description: Quality gate to reduce generic, decorative and inconsistent AI-generated interfaces.
---

# Anti-AI Design Quality Gate

## Shared quality rules

This Skill must also follow `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`. For design/UI output, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md`, `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`, and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md` as applicable. For code/handoff work, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md` and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. Do not create a separate or conflicting quality standard inside this Skill.


Normative references: `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md`, `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`, and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md`. Apply those shared rules; do not create a separate visual standard for this Skill.

## Required process

1. Inspect the approved Brief, existing screens, Design Direction, Tokens and real content.
2. Identify the user task and the one most important information/action hierarchy.
3. Compare the proposed design with the existing Workbench design system and relevant evidence.
4. Flag generic patterns only when they are not justified by the brief; do not ban a visual technique categorically.
5. Review fresh screenshots or Penpot nodes; if unavailable, return `VISUAL_REVIEW_NOT_RUN`.
6. Remove decoration that has no functional, semantic or brand purpose.

## Review dimensions

### Product fit
- Does every major element support a user task?
- Is the information hierarchy appropriate for the data and user intent?
- Are real content lengths and edge cases considered?

### Visual craft
- Is there one coherent visual direction?
- Are typography, spacing, color and surfaces consistent?
- Are gradients, glass effects, shadows and rounded cards used only when supported by the direction and not repeated by default?
- Does the result have a product-specific reason to look this way, beyond common AI-generated defaults?
- Is the visual emphasis concentrated rather than spread across badges, colors, cards and motion?
- Are icons and illustrations functional rather than filler?

### Platform behavior
- Does navigation follow platform conventions?
- Are touch targets, safe areas, back behavior and keyboard states considered?
- Are accessibility contrast and text scaling addressed?

### Interaction completeness
- Are loading, empty, error, disabled and success states defined?
- Does each primary action have a meaningful response?
- Are transitions coherent and not over-animated?

## Reject or revise when

- The UI is a generic dashboard unrelated to the actual task.
- Every section is a floating rounded card by default.
- There are gratuitous purple gradients, glassmorphism, glows or decorative charts.
- A screenshot is flattened into an image instead of editable components without a justified exception.
- Different reference styles have been mixed without a clear system.
- The design hides important information behind unnecessary whitespace or decoration.

## Output

Use `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md`. Report `PASS`, `PASS_WITH_FOLLOW_UPS`, `BLOCKED` or `NOT_RUN`; do not invent a numeric quality score.

List specific findings, severity, evidence, recommended fix and acceptance criteria. Avoid subjective comments with no actionable explanation.

---

# V6 Agent Kit Contract

Purpose: Identify generic/template-like design signals and propose specific evidence-based improvements.

## Required input contract
["project_id", "design_ir_ref", "target_audience", "brand_constraints"]

## Output contract
["pattern_risks", "genericity_signals", "concrete_revisions", "tradeoffs", "evidence_refs"]

## Capability allowlist (maximum; runtime grant still required)
project.read, design_ir.read, research.read, evidence.read, decision.propose

## Mutating tools
decision.propose

## Approval boundary
No arbitrary subjective score as sole pass/fail; no copying protected design.

## Failure behavior
- Missing capability or denied resource: stop; report `FORBIDDEN` / `POLICY_BLOCKED`; do not retry with a broader tool.
- Missing or stale evidence: mark unknown and request review; do not fabricate.
- Idempotency conflict: preserve original operation and report `IDEMPOTENCY_KEY_REUSED`.
- Penpot divergence: set `needs_reconciliation`; do not auto-force.
- Partial output: return explicit incomplete status and unresolved refs.

## Persistence boundary
Persist only explicit project artifacts, decisions, checkpoints, task outputs and audit events. Do not persist hidden reasoning or full conversation transcripts.

