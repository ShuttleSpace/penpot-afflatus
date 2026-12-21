---
name: quality-review
description: Review code, product UI, design artifacts and Agent changes against the Workbench quality contract; find concrete defects and provide evidence-based acceptance status.
---

# Quality Review

## When to use

After an implementation slice, before Phase/Task acceptance, after a Penpot ChangeSet, or when checking whether code/UI matches the approved system.

## Shared quality contract

Follow `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md` and the applicable detailed standards in `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/`. Do not create a conflicting Skill-specific quality system.

## Workflow

1. Read the Task acceptance criteria and the applicable `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/` standards.
2. Inspect the complete diff and affected surrounding modules/screens; do not review only the Agent summary.
3. Run or inspect formatter, linter, type/schema validators and relevant tests.
4. For UI/design, inspect fresh screenshots or the actual Penpot nodes, compare neighboring screens and run `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/VISUAL-REVIEW-CHECKLIST.md`.
5. Check architecture, authorization, rights lineage, idempotency, error states and external side effects where relevant.
6. Search for placeholder behavior, fake data, dead code, unused dependencies, unscoped TODOs, noisy logging and generic AI design patterns.
7. Classify each finding P0–P3 with location, evidence and reproducible impact.
8. Return a verdict without silently fixing unrelated code. Fix only when authorized by the task.

## Required output

- `status`: PASS / PASS_WITH_FOLLOW_UPS / BLOCKED / FAIL / NOT_RUN
- `scope_review`
- `commands_and_raw_results`
- `findings[]`: severity, location, evidence, user impact, recommended fix, acceptance criteria
- `visual_review`: screenshot refs or `NOT_RUN` reason
- `security_and_data_review`
- `known_gaps`

## Rules

- Never use a single subjective score as the only gate.
- No finding may be based only on taste; cite a brief, token, usability issue, platform convention or screenshot evidence.
- A test not run is not a pass. A mock is not a real integration test.
- Do not self-approve final Design Direction, Penpot ChangeSet or Handoff baseline.
- Do not hide P0/P1 issues in a general summary.
