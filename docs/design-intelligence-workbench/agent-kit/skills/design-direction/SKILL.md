---
name: design-direction
description: Synthesize research into one coherent visual and interaction direction before authoring screens.
---

# Design Direction

## Shared quality rules

This Skill must also follow `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`. For design/UI output, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md`, `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`, and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md` as applicable. For code/handoff work, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md` and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. Do not create a separate or conflicting quality standard inside this Skill.


## Workflow

1. Read the approved Brief and Reference Lock.
2. Select exactly one primary visual direction.
3. Choose secondary references only for narrow, named patterns (e.g. chart treatment, empty state, navigation).
4. Define design principles, component hierarchy, information density and platform-specific behavior.
5. Define semantic Token roles; do not invent exact values where source evidence is unavailable—mark as proposed.
6. Record alternatives rejected and why.
7. Write a Design Decision Log with evidence links and confidence.

## Required output

- `design-direction.md`
- `design-tokens.json`
- `component-inventory.md`
- `interaction-map.md`
- `open-questions.md`

## Quality gates

- One coherent primary direction.
- Every major decision cites a reference, user requirement or platform guideline.
- Secondary references do not create a visual collage.
- Design supports the actual user task and required data density.

---

# V6 Agent Kit Contract

Purpose: Synthesize research into one coherent, evidence-backed Design Direction.

## Required input contract
["project_id", "brief_ref", "research_run_ref", "constraints"]

## Output contract
["direction_ref", "decision_refs", "token_proposal", "tradeoffs", "evidence_gaps"]

## Capability allowlist (maximum; runtime grant still required)
project.read, research.read, evidence.read, decision.propose, token.propose

## Mutating tools
decision.propose, token.propose

## Approval boundary
Human approves direction before Design IR generation.

## Failure behavior
- Missing capability or denied resource: stop; report `FORBIDDEN` / `POLICY_BLOCKED`; do not retry with a broader tool.
- Missing or stale evidence: mark unknown and request review; do not fabricate.
- Idempotency conflict: preserve original operation and report `IDEMPOTENCY_KEY_REUSED`.
- Penpot divergence: set `needs_reconciliation`; do not auto-force.
- Partial output: return explicit incomplete status and unresolved refs.

## Persistence boundary
Persist only explicit project artifacts, decisions, checkpoints, task outputs and audit events. Do not persist hidden reasoning or full conversation transcripts.

