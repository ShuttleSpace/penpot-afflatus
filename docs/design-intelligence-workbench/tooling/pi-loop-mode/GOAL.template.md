# GOAL.md — Pi Loop Mode

> This is a generated execution contract for one phase only. Replace `N` and the request path before running. The V6 `AGENTS.md`, task records and normative contracts remain authoritative.

## Workspace layout
- Canonical root: `penpot-afflatus/` (open this as the Pi/IDE workspace).
- Product source: the workspace root itself (`project_root: "."` in `workspace-layout.json`); task paths resolve from the workspace root.
- All docs, scripts, loop state and evidence paths are relative to the root. Verify with `bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/workspace_paths.py --require-project`.

## Objective
Complete Design Intelligence Workbench V6 Phase N only, producing either (a) a verified `passed` phase result or (b) an evidence-backed `needs_user_input` handoff. Do not enter Phase N+1.

## Required reading
- `AGENTS.md`
- `docs/design-intelligence-workbench/tooling/pi-loop-mode/README.md`
- `docs/design-intelligence-workbench/implementation/phase-N/README.md`
- every task's `.json` and `.md` record under `docs/design-intelligence-workbench/implementation/phase-N/tasks/`
- applicable quality, architecture, security, contract and acceptance documents referenced by those tasks
- the phase-specific request file

## Execution rules
- One concrete task/subtask per iteration.
- Respect dependencies, allowed paths and forbidden changes exactly.
- Use the project's quality Skills and hard gates; no AI slop, overengineering, false completion or scope expansion.
- Preserve existing user work and never weaken the checker.
- Record tangible artifacts, raw test output and progress on every iteration.
- Real external systems must be tested for real; mocks never satisfy real-integration criteria.
- Never fabricate authorization, approval, credentials or user decisions.
- Do not emit `LOOP_BLOCKED:` for a human approval boundary. Create a blocker handoff and use `needs_user_input` terminal state.

## Completion
Run `bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase N`. Stop only when it exits 0 and prints either `TERMINAL_STATE: PASSED` or `TERMINAL_STATE: NEEDS_USER_INPUT`. The latter is a handoff, not phase approval. User approval in accordance with `AGENTS.md` is still required before the next phase.

## Forbidden
- Phase N+1 implementation
- unapproved dependency/toolchain/architecture changes
- destructive or external writes without approved scope
- test deletion, gate weakening, fake evidence, mock-as-real claims
- unrelated refactors or speculative abstractions
