# Pi Loop Request — Design Intelligence Workbench Phase 0

## Workspace root

The canonical workspace is `penpot-afflatus/`. Pi must be launched with this folder as its working directory. Product source and prototypes belong directly under `penpot-afflatus/` (`project_root: "."` in `workspace-layout.json`); the specification, task manifests and scripts remain in `penpot-afflatus/docs/design-intelligence-workbench/`; Pi runtime state is in workspace-root `.pi/loop/`. All task/evidence paths are relative to this root. Run `bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/workspace_paths.py --require-project` before starting.

## Goal
Complete only Phase 0 technical feasibility for Design Intelligence Workbench V6. Produce a verified Phase 0 result or a complete `needs_user_input` handoff. Do not implement Phase 1 or any later phase.

## Authoritative documents — read in this order
1. `docs/design-intelligence-workbench/AGENTS.md` and `docs/design-intelligence-workbench/quality/README.md`.
2. `docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`, `docs/design-intelligence-workbench/quality/QUALITY-GATES.md`, and the applicable Rust/UI/anti-AI-slop rules.
3. `docs/design-intelligence-workbench/implementation/phase-0/README.md`.
4. All eight `docs/design-intelligence-workbench/implementation/phase-0/tasks/P0-*.json` and matching `.md` task files.
5. `docs/design-intelligence-workbench/architecture/system.md`, `docs/design-intelligence-workbench/architecture/dependency-rules.md`, `docs/design-intelligence-workbench/domain/model.md`.
6. `docs/design-intelligence-workbench/contracts/protocol.md`, relevant `docs/design-intelligence-workbench/contracts/schemas/`, and `docs/design-intelligence-workbench/design-ir/spec.md` / its schemas.
7. `docs/design-intelligence-workbench/security/policy.md`, `docs/design-intelligence-workbench/security/authorization-matrix.md`, `docs/design-intelligence-workbench/security/source-rights.md`, `docs/design-intelligence-workbench/penpot/integration.md`, `docs/design-intelligence-workbench/idempotency/contract.md`.
8. `docs/design-intelligence-workbench/tooling/ohm/README.md` when running Rust commands; `docs/design-intelligence-workbench/tooling/pi-loop-mode/README.md` for loop behavior.

Do not load every historical V4/V5.1 file into every iteration. Consult V4 originals only when a V6 field mapping explicitly points there or an unresolved contradiction is found.

## Scope and tasks
Execute P0-01 through P0-08 strictly according to each task's own objective, allowed paths, forbidden changes, acceptance criteria, required tests, blockers and rollback. Respect the task dependency graph in `docs/design-intelligence-workbench/implementation/phase-0/README.md`.

## Non-negotiable constraints
- The root `docs/design-intelligence-workbench/AGENTS.md` and normative V6 contracts take precedence over generated `GOAL.md` wording.
- Only use disposable prototype files, user-authorized test assets/accounts and temporary Penpot files.
- Never use production Penpot projects, real customer data, personal secrets or unapproved source material.
- Do not change crate boundaries, public contracts, database semantics, product scope or toolchain policy.
- Use `docs/design-intelligence-workbench/scripts/cargo-ohm.sh` from the `penpot-afflatus/` workspace (or a nested directory) only for local development on supported hosts. Use the official Rust toolchain for release/CI-equivalent verification.
- Do not call `LOOP_BLOCKED:`. If a human-owned input is required, finish all independent safe work, write a precise blocker handoff and set the result state to `needs_user_input`; do not fabricate an assumption.
- Do not claim success from a mock, stub, screenshot placeholder, generated report without test output, or model assertion.
- Do not advance to Phase 1.

## Durable state
Maintain:
- `.pi/loop/phase-0/PROGRESS.md` — task-by-task progress, current task, last successful command, next action.
- `.pi/loop/phase-0/ASSUMPTIONS.md` — only reversible assumptions; critical decisions must be blockers, not assumptions.
- `.pi/loop/phase-0/reports/` — raw command output, screenshots, recordings, capability snapshots and test evidence.
- `.pi/loop/phase-0/result.json` — machine-readable result conforming to `docs/design-intelligence-workbench/tooling/pi-loop-mode/phase-result.schema.json`.

For every task, map all acceptance criteria and required tests from its JSON manifest. Evidence paths in result.json must be repository-relative and point to real non-empty files.

## Terminal behavior
- Set `state: "passed"` only if all eight tasks pass every criterion and required test, with real evidence.
- Set `state: "needs_user_input"` only when independent safe work is exhausted and one or more tasks genuinely require a user-owned credential, environment, permission or decision. Include the blocker, why it cannot be safely assumed, exactly what the user must provide/decide, and the artifact evidence already collected.
- Otherwise keep `state: "in_progress"` or `state: "failed"`.
- Run `bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase 0` after every result update. The loop may stop only when the checker reports `PASSED` or `NEEDS_USER_INPUT`.

## Completion report
Write `.pi/loop/phase-0/PHASE-REPORT.md` with outcomes for P0-01…P0-08, raw test references, screenshots/recordings, unverified integrations, risks and rollback. A `needs_user_input` report is a handoff, not a passed Phase 0.
