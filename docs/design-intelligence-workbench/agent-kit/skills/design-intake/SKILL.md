---
name: design-intake
description: Convert a product/UI request into a structured Design Brief before research or design work.
---

# Design Intake

## Shared quality rules

This Skill must also follow `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`. For design/UI output, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md`, `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`, and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md` as applicable. For code/handoff work, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md` and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. Do not create a separate or conflicting quality standard inside this Skill.


## Preconditions
- The user has described a product, feature, page, or workflow.
- If platform or user outcome is materially unclear, ask one concise question; otherwise state a reasonable assumption.

## Steps
1. Identify product goal, target user, primary tasks, platform, device constraints and business constraints.
2. Separate confirmed facts, assumptions and open questions.
3. Define screen/flow scope without inventing unspecified features.
4. Save the Design Brief using Engine tools.
5. Create or resume the project Workflow Checkpoint at `research`.

## Output
A versioned Design Brief with goals, users, tasks, platform, constraints, non-goals and open questions.

## Rules
- Do not start drawing before the brief is sufficient.
- Do not claim user research or product analytics that were not supplied.

---

# V6 Agent Kit Contract

Purpose: Transform a product/UI request into a versioned Design Brief.

## Required input contract
["project_id?", "user_request", "platform_constraints?"]

## Output contract
["brief_ref", "confirmed_facts", "assumptions", "open_questions", "next_stage"]

## Capability allowlist (maximum; runtime grant still required)
project.read, brief.create, brief.update, workflow.checkpoint.write

## Mutating tools
brief.update, workflow.checkpoint.write

## Approval boundary
Human confirms material ambiguity and approved scope.

## Failure behavior
- Missing capability or denied resource: stop; report `FORBIDDEN` / `POLICY_BLOCKED`; do not retry with a broader tool.
- Missing or stale evidence: mark unknown and request review; do not fabricate.
- Idempotency conflict: preserve original operation and report `IDEMPOTENCY_KEY_REUSED`.
- Penpot divergence: set `needs_reconciliation`; do not auto-force.
- Partial output: return explicit incomplete status and unresolved refs.

## Persistence boundary
Persist only explicit project artifacts, decisions, checkpoints, task outputs and audit events. Do not persist hidden reasoning or full conversation transcripts.

