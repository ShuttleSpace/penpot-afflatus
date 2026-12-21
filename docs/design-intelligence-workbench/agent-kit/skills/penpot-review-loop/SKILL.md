---
name: penpot-review-loop
description: Turn human Penpot feedback into small, approved, verifiable design changes.
---

# Penpot Review Loop

## Shared quality rules

This Skill must also follow `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`. For design/UI output, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md`, `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`, and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md` as applicable. For code/handoff work, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md` and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. Do not create a separate or conflicting quality standard inside this Skill.


## Steps
1. Read the Review Issue and its exact Penpot Page/Node anchor.
2. Inspect the current Penpot state; do not rely on stale screenshots.
3. Restate the requested outcome and acceptance criteria.
4. Create a ChangeSet with explicit affected nodes and risk.
5. Pause for approval before any write.
6. Apply the approved ChangeSet in small batches.
7. Read the file again and verify expected results.
8. Attach before/after previews and update the Review Issue.

## Rules
- Do not expose or call raw arbitrary `execute_code`.
- Do not delete, overwrite or globally restyle without explicit confirmation.
- If the target changed since planning, re-inspect and rebase.
- On disconnect, reconcile actual Penpot state before retrying.

---

# V6 Agent Kit Contract

Purpose: Convert human review feedback into issues and safe incremental ChangeSets.

## Required input contract
["project_id", "review_feedback", "penpot_anchor_refs", "baseline_ref"]

## Output contract
["review_issue_refs", "proposed_changeset_ref", "conflicts", "verification_plan"]

## Capability allowlist (maximum; runtime grant still required)
review_issue.read, review_issue.create, penpot.file.inspect, penpot.changeset.create, penpot.verify.read

## Mutating tools
review_issue.create, penpot.changeset.create

## Approval boundary
Human approves every write; targeted manual edits require conflict report.

## Failure behavior
- Missing capability or denied resource: stop; report `FORBIDDEN` / `POLICY_BLOCKED`; do not retry with a broader tool.
- Missing or stale evidence: mark unknown and request review; do not fabricate.
- Idempotency conflict: preserve original operation and report `IDEMPOTENCY_KEY_REUSED`.
- Penpot divergence: set `needs_reconciliation`; do not auto-force.
- Partial output: return explicit incomplete status and unresolved refs.

## Persistence boundary
Persist only explicit project artifacts, decisions, checkpoints, task outputs and audit events. Do not persist hidden reasoning or full conversation transcripts.

