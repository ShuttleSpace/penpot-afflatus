# Pi Loop Request — Phase N

## Workspace root

Run Pi from `penpot-afflatus/`, and product source is the workspace root configured as `project_root: "."` in `workspace-layout.json`. Product source paths use root-relative paths such as `crates/...`; task manifests, scripts, `.pi/` loop state and evidence paths are relative to `penpot-afflatus/`. Verify with `bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/workspace_paths.py --require-project`.

## Goal
Complete only Design Intelligence Workbench V6 Phase N. Produce either a verified `passed` result or an evidence-backed `needs_user_input` handoff. Do not start Phase N+1.

## Required reading
1. `docs/design-intelligence-workbench/AGENTS.md` and `docs/design-intelligence-workbench/quality/README.md`.
2. `docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`, `docs/design-intelligence-workbench/quality/QUALITY-GATES.md`, and relevant language/UI/design standards.
3. `docs/design-intelligence-workbench/implementation/phase-N/README.md`.
4. Every task's `.json` and `.md` record under `docs/design-intelligence-workbench/implementation/phase-N/tasks/`.
5. Every architecture, domain, contract, security, migration and acceptance document referenced by those task records.
6. `docs/design-intelligence-workbench/tooling/pi-loop-mode/README.md` and `docs/design-intelligence-workbench/tooling/ohm/README.md` where relevant.

## Scope
Execute only task IDs defined in `docs/design-intelligence-workbench/implementation/phase-N/tasks/`, respecting dependency graph, allowed paths, forbidden changes, tests, blockers and rollback exactly. The task JSON manifests are the machine-readable source of truth; the matching Markdown files supply implementation context.

## Hard constraints
- Root `docs/design-intelligence-workbench/AGENTS.md` and normative contracts outrank generated `GOAL.md` and model suggestions.
- No unapproved product scope, crate boundary, public contract, schema, database semantic, technology or dependency changes.
- No unrelated refactors, empty scaffolding, speculative abstraction, fake data, fake integrations or AI-slop UI.
- Use the Ohm helper only for supported local development; official Rust is required for CI/release verification.
- Never fabricate approvals, credentials, external test results or evidence.
- Never weaken or modify the phase checker to obtain a pass.
- Do not emit `LOOP_BLOCKED:` for a user-owned decision; make a precise `needs_user_input` handoff instead.

## Durable state
Before execution, run:

```bash
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/init-pi-loop-phase.py --phase N
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase N --self-test
```

Maintain `.pi/loop/phase-N/PROGRESS.md`, `ASSUMPTIONS.md`, `result.json`, `PHASE-REPORT.md` and `reports/`. Store only repository-relative, non-empty evidence paths in `result.json`; no secrets or hidden reasoning.

## Completion
Run `bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase N` after each result update. The loop may stop only on `TERMINAL_STATE: PASSED` or `TERMINAL_STATE: NEEDS_USER_INPUT`. A needs-user-input handoff is not a passed phase. The user must approve the phase gate before Phase N+1.
