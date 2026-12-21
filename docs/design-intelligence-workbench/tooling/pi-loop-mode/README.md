# Pi Loop Mode — docs-first workspace runbook

**Purpose:** execute one approved Workbench phase per loop. The complete specification is stored under `docs/design-intelligence-workbench/`; product source is rooted directly at the workspace root (`project_root: "."`); runtime progress is written to workspace-root `.pi/loop/`.

## 1. Install and verify

```bash
pi install npm:pi-loop-mode
```

Restart Pi, open `penpot-afflatus/` as the workspace and product source root, then run `/loop help`. Verify `goal`, `prepare`, `run`, `status`, `stats`, `finish`, `stop` and `end`. Review the installed package code and license before use.

## 2. Verify the workspace and initialize a phase

Run all commands below from `penpot-afflatus/`:

```bash
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/workspace_paths.py --require-project
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/init-pi-loop-phase.py --phase 0
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase 0 --self-test
```

`workspace_paths.py` must report the workspace root, `SPEC_ROOT=<root>/docs/design-intelligence-workbench`, and `PROJECT_ROOT=<root>` with `PROJECT_ROOT_REL=.`. The project root is read from the relative `workspace-layout.json`; no environment variables or directory-name inference are used.

Use a dedicated Git worktree and branch for a long-running loop. Keep production credentials, actual user databases and production Penpot files out of the worktree. Pi packages run with the current process permissions; do not assume loop mode is a sandbox.

## 3. Goal → Prepare → Review → Run

The canonical Phase 0 request is `docs/design-intelligence-workbench/tooling/pi-loop-mode/PHASE-0-REQUEST.md`. For a later phase, use `docs/design-intelligence-workbench/tooling/pi-loop-mode/PHASE-REQUEST.template.md`, replacing `N` with the authorized phase and listing its exact task IDs.

Start Phase 0 with this Goal (the completion checker is independent of the model's self-report):

```text
/loop goal Complete Design Intelligence Workbench Phase 0 only. Read workspace-root AGENTS.md and docs/design-intelligence-workbench/AGENTS.md. Follow docs/design-intelligence-workbench/tooling/pi-loop-mode/PHASE-0-REQUEST.md, all P0 task manifests, canonical contracts, quality gates and security constraints. Complete only P0-01 through P0-08 with real evidence. Do not implement Phase 1. Stop only when the checker reports PASSED or NEEDS_USER_INPUT. --check "bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase 0" --check-timeout 600 --max 40 --until-done
```

Prepare with the exact request file:

```text
/loop prepare --model <strong-planning-model> --file docs/design-intelligence-workbench/tooling/pi-loop-mode/PHASE-0-REQUEST.md
```

Review the generated `GOAL.md` and check script before Run. Ensure they preserve the exact task manifest acceptance criteria, allowed/forbidden paths, quality contract, safety boundaries and checker command. Do not accept a model-generated plan that widens scope or weakens gates.

Then run:

```text
/loop run --model <coding-model> --rescue-model <strong-review-model>
```

`--max 40` is a safety cap per execution segment. If reached, inspect Git diff, `/loop status`, `PROGRESS.md` and `result.json` before `/loop resume --max 40`. Do not remove the cap to create an unbounded process.

## 4. Phase isolation and approval

- Run one approved phase at a time. Never allow automatic transition from Phase N to N+1.
- Task manifests live at `docs/design-intelligence-workbench/implementation/phase-N/tasks/`.
- Pi state lives outside the docs package at workspace-root `.pi/loop/phase-N/`.
- Evidence paths in `result.json` are workspace-root-relative. Source outputs must be inside the configured project root (the workspace root by default); normative specification outputs are inside `docs/design-intelligence-workbench/`.
- A `passed` checker result is necessary but not sufficient: the user must explicitly approve the phase gate.
- `needs_user_input` is a terminal handoff, not a pass and not permission to start the next phase.

## 5. Objective checker and terminal states

The mandatory `--check` command is:

```bash
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase N
```

`--until-done` stops only when this command exits successfully. A model statement such as `LOOP_DONE:` is not evidence. The checker reads task manifests from `docs/design-intelligence-workbench/implementation/` and checks evidence paths against the workspace root.

`result.json` must validate against `docs/design-intelligence-workbench/tooling/pi-loop-mode/phase-result.schema.json`. The default runtime layout is:

```text
.pi/loop/phase-N/
  PROGRESS.md
  ASSUMPTIONS.md
  result.json
  PHASE-REPORT.md
  reports/...
```

Terminal states:
- `passed`: every task, acceptance criterion and required test passed; evidence files exist. Checker exits 0. User phase approval is still required.
- `needs_user_input`: all safe independent work is complete; remaining tasks have evidence-backed user-owned blockers. Checker exits 0 to stop the loop, but this is not phase approval.
- `in_progress` or `failed`: checker exits nonzero; continue only within the same authorized phase.

The checker validates evidence structure and task coverage. It cannot prove visual quality, external Penpot behavior or honesty of arbitrary logs; inspect actual screenshots, read-back results and raw outputs.

## 6. Critical loop-mode guardrails

1. Always use `--until-done` with the objective checker. In endless mode, `LOOP_DONE:` may transition into improvement work rather than stop.
2. Do not use `LOOP_BLOCKED:` for a user-owned approval boundary. This extension may instruct the model to record assumptions and continue. Instead complete all safe independent work, write a blocker with evidence into `result.json`, set `needs_user_input`, and let the checker stop.
3. Never modify paths outside the current task's `allowed_paths`, except workspace-root `.pi/loop/**` orchestration state and the specific report/evidence paths authorized by that task.
4. Never change the checker, task criteria, tests or result schema to manufacture a pass.
5. Never use production credentials, actual user data or the user's production Penpot file in an unattended loop.
6. If an external operation's outcome is unknown, read remote state and reconcile before retrying. Do not blindly duplicate Penpot writes.
7. Never assume licensing, privacy, security, schema, architecture or destructive-operation approval.

## 7. Iteration discipline

Each loop turn should make one concrete, reviewable progress batch:

1. Read workspace-root `.pi/loop/phase-N/PROGRESS.md`, the selected task JSON/Markdown and dependencies.
2. Re-check task `allowed_paths` and `forbidden_changes`.
3. Read the relevant canonical standards under `docs/design-intelligence-workbench/quality/`, contracts, security and design-ir.
4. Make the smallest valid change.
5. Run focused tests and save raw output under workspace-root `.pi/loop/phase-N/reports/` or the task's explicitly authorized evidence path.
6. Update progress, task evidence and `result.json` truthfully.
7. Run `bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase N`.
8. If it fails, fix the missing criterion; do not merely rewrite the report.

After context compaction/restart, reconstruct state from files and Git diff, not from conversation memory.

## 8. Operator commands

```text
/loop status
/loop stats
/loop finish
/loop stop
/loop resume --max 40
/loop end
```

Use `Esc` to pause. Review diffs and untracked files between execution segments.

## 9. Completion report

A phase report must contain task IDs, exact changed paths, Git diff summary, each acceptance criterion mapped to evidence, commands and raw outputs, external integration status (`verified` / `unverified` / `blocked`), UI screenshots/recordings where applicable, performance measurements, risks, blockers, rollback and checker output. Never claim a test or visual review not actually run.
