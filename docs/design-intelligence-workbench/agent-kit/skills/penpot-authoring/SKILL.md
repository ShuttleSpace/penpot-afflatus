---
name: penpot-authoring
description: Create or update editable Penpot designs through the Design Intelligence Penpot Gateway MCP, which wraps the official Penpot MCP.
---

# Penpot Authoring

## Shared quality rules

This Skill must also follow `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`. For design/UI output, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md`, `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`, and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md` as applicable. For code/handoff work, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md` and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. Do not create a separate or conflicting quality standard inside this Skill.


## Preconditions

- Design Brief and Design Direction are approved.
- Reference Lock exists.
- Target Penpot session/file is explicitly identified through the Penpot Gateway.
- Existing file structure has been inspected.

## Workflow

1. Read the current pages, components, styles and relevant nodes.
2. Propose a ChangeSet with operations, target nodes, impact and verification steps.
3. Ask for approval before writes.
4. Apply one page/component batch at a time.
5. Read the result back and verify structure and appearance.
6. Record ChangeSet ID, result and any unsupported capability.

## Rules

- Use only typed Gateway operations and native editable shapes, text and components wherever practical.
- Reuse existing components and tokens before adding new ones.
- Never overwrite or delete approved assets without explicit confirmation.
- Never call raw arbitrary `execute_code`; never claim success when a Gateway operation failed, timed out or was not verified.
- Do not blindly retry non-idempotent writes after a disconnect.
- Use Motion Spec for animation behavior that Penpot cannot represent.

---

# V6 Agent Kit Contract

Purpose: Create a typed and reviewable Penpot ChangeSet from approved IR.

## Required input contract
["project_id", "design_ir_ref", "penpot_link_ref", "target_scope"]

## Output contract
["changeset_ref", "impact_summary", "unsupported_features", "preconditions", "expected_results"]

## Capability allowlist (maximum; runtime grant still required)
penpot.sessions.read, penpot.capabilities.read, penpot.file.inspect, penpot.changeset.create, penpot.changeset.read, penpot.apply.request

## Mutating tools
penpot.changeset.create, penpot.apply.request

## Approval boundary
Cannot approve own ChangeSet; apply only after human approval for exact hash.

## Failure behavior
- Missing capability or denied resource: stop; report `FORBIDDEN` / `POLICY_BLOCKED`; do not retry with a broader tool.
- Missing or stale evidence: mark unknown and request review; do not fabricate.
- Idempotency conflict: preserve original operation and report `IDEMPOTENCY_KEY_REUSED`.
- Penpot divergence: set `needs_reconciliation`; do not auto-force.
- Partial output: return explicit incomplete status and unresolved refs.

## Persistence boundary
Persist only explicit project artifacts, decisions, checkpoints, task outputs and audit events. Do not persist hidden reasoning or full conversation transcripts.

