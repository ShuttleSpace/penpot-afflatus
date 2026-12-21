# Implementation Plan — Phase 0 to Phase 7

## Quality requirements

Every task inherits `docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`, the applicable code/UI/design standard in `docs/design-intelligence-workbench/quality/`, and `docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. UI tasks also require screenshot review or an explicit `VISUAL_REVIEW_NOT_RUN` status. No AI-generated scaffolding, fake data, generic decorative UI or unrequested scope expansion is acceptable.


Task-level specifications are stored as one Markdown file and one JSON record per task under each phase. `task.schema.json` validates the JSON descriptors.

## Execution policy
- Execute one task at a time or explicitly declared independent tasks in parallel. Dependencies are hard constraints.
- `allowed_paths` are the only default writable paths; product source paths use `{{PROJECT_ROOT}}/` and resolve to `penpot-afflatus/` under `workspace-layout.json`; orchestration and normative specs remain at `penpot-afflatus/docs/design-intelligence-workbench/`. If a required change falls outside them, stop and request scope expansion.
- `forbidden_changes` apply even if the agent believes they simplify implementation.
- Each Task ID has independent acceptance criteria and required evidence. Generic “build passes” is not enough.
- Phase 0 is a decision gate. If a primary technology fails, present options, impact and migration cost; do not autonomously select a replacement.
- Phase 1 onward must not assume any Phase 0 integration passed unless its evidence report explicitly states so.

## Task count
- Phase 0: 8
- Phase 1: 6
- Phase 2: 4
- Phase 3: 4
- Phase 4: 4
- Phase 5: 5
- Phase 6: 4
- Phase 7: 4
- Total: 39 independently described tasks

## Critical path
Phase 0 gates → P1-01..P1-06 → P2 library foundation → P3 research → P4 IR → P5 Penpot → P6 Handoff/Agent → P7 end-to-end release. P0 technical validations may run in parallel where dependencies permit; do not parallelize tasks sharing the same Penpot test file or SQLite data directory.


## Optional execution tooling
- Local Rust iteration may use `docs/design-intelligence-workbench/scripts/cargo-ohm.sh` from any directory inside `penpot-afflatus/`; the helper resolves the core workspace root and runs Cargo against its root `Cargo.toml`; see `docs/design-intelligence-workbench/tooling/ohm/README.md`. Official upstream Rust remains the CI/release gate.
- Unattended execution through Pi uses `docs/design-intelligence-workbench/tooling/pi-loop-mode/README.md`. It must run one phase at a time and use the canonical phase checker; a blocker handoff does not pass the phase.
