---
name: design-research
description: Research real product references before proposing UI. Use for any new screen, flow, redesign or product UI task.
---

# Design Research

## Shared quality rules

This Skill must also follow `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`. For design/UI output, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md`, `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`, and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md` as applicable. For code/handoff work, apply `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md` and `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. Do not create a separate or conflicting quality standard inside this Skill.


## Required inputs

- Product goal and target user.
- Platform(s).
- Primary user task(s).
- Constraints and known design system.

If one critical input is missing, ask one focused question; otherwise state assumptions and continue.

## Workflow

1. Parse the brief into product category, task, platform, screen types, interaction needs and visual constraints.
2. Query the local library first. Use external sources only when their connector is enabled and the current source policy allows the requested action.
3. Search styles before individual screens when a visual direction is required; search flows when task sequencing matters.
4. Compare multiple products. Do not infer a universal pattern from one example.
5. Record each reference with source URL, capture date, permitted use and evidence status.
6. Explain why each reference is relevant and what is not transferable.
7. Output a Reference Set and an Evidence Gap list.

## Output

- `research-report.md`
- `reference-lock.json`
- `pattern-comparison.md`

## Rules

- Never scrape, bulk download or index a restricted source.
- Never report revenue/download signals as proof that a particular UI pattern converts.
- Distinguish observed fact, model inference and recommendation.
- Preserve source attribution and policy constraints.

---

# V6 Agent Kit Contract

Purpose: Gather rights-aware, evidence-linked references and a Research Board.

## Required input contract
["project_id", "brief_ref", "research_constraints", "source_scope"]

## Output contract
["research_run_ref", "reference_candidates", "evidence_refs", "limitations", "rights_summary"]

## Capability allowlist (maximum; runtime grant still required)
project.read, design.search, evidence.read, research.create, reference_lock.propose

## Mutating tools
research.create, reference_lock.propose

## Approval boundary
Human approves reference lock and any external source access.

## Failure behavior
- Missing capability or denied resource: stop; report `FORBIDDEN` / `POLICY_BLOCKED`; do not retry with a broader tool.
- Missing or stale evidence: mark unknown and request review; do not fabricate.
- Idempotency conflict: preserve original operation and report `IDEMPOTENCY_KEY_REUSED`.
- Penpot divergence: set `needs_reconciliation`; do not auto-force.
- Partial output: return explicit incomplete status and unresolved refs.

## Persistence boundary
Persist only explicit project artifacts, decisions, checkpoints, task outputs and audit events. Do not persist hidden reasoning or full conversation transcripts.

