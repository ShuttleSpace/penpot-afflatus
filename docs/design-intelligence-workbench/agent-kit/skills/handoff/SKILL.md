---
name: handoff
description: Produce a complete, implementation-ready design package from approved Penpot work.
---

# Design Handoff

## Shared quality rules

This Skill must also follow `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`. For design/UI output, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md`, `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`, and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md` as applicable. For code/handoff work, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md` and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. Do not create a separate or conflicting quality standard inside this Skill.


## Preconditions
- Design Direction and Reference Lock are confirmed.
- Required Review Issues are closed or explicitly deferred.
- Penpot pages and components have passed verification.

## Steps
1. Inspect the final Penpot file and map pages/components to project Screen Specs.
2. Export only assets permitted by source policy.
3. Produce tokens, component inventory, screen specs, interaction map and motion notes.
4. Include responsive/platform/accessibility behavior and all important states.
5. Include Penpot references, evidence manifest and version/hash manifest.
6. Verify the package in a fresh Agent context.

## Rules
- Do not treat a screenshot as a substitute for layout and interaction specifications.
- Do not include third-party restricted binary assets.
- Mark estimated values and unresolved implementation questions.

---

# V6 Agent Kit Contract

Purpose: Generate a versioned, auditable Design Handoff from an approved baseline.

## Required input contract
["project_id", "baseline_ref", "handoff_options"]

## Output contract
["handoff_ref", "manifest_ref", "artifact_hashes", "validation_report", "rights_attribution"]

## Capability allowlist (maximum; runtime grant still required)
project.read, design_ir.read, baseline.read, asset.export, handoff.create, handoff.read

## Mutating tools
handoff.create

## Approval boundary
Human approves baseline and exports; recheck rights at export time.

## Failure behavior
- Missing capability or denied resource: stop; report `FORBIDDEN` / `POLICY_BLOCKED`; do not retry with a broader tool.
- Missing or stale evidence: mark unknown and request review; do not fabricate.
- Idempotency conflict: preserve original operation and report `IDEMPOTENCY_KEY_REUSED`.
- Penpot divergence: set `needs_reconciliation`; do not auto-force.
- Partial output: return explicit incomplete status and unresolved refs.

## Persistence boundary
Persist only explicit project artifacts, decisions, checkpoints, task outputs and audit events. Do not persist hidden reasoning or full conversation transcripts.

