# Phase 4 Report

Status: passed

Phase 4 delivers the brief-to-decision direction workflow, the project design system token lifecycle, the Design IR validator with versioned persistence, and the multi-page Screen Spec with responsive intent.

## Tasks

| Task | State | Evidence |
|---|---|---|
| P4-01 Brief-to-decision workflow | passed | `docs/design-intelligence-workbench/implementation/evidence/phase-4/p4-01.md`, `p4-01-tests.log` |
| P4-02 Project Design System and token lifecycle | passed | `p4-02.md`, `p4-02-tests.log` |
| P4-03 Design IR validator and persistence | passed | `p4-03.md`, `p4-03-tests.log` |
| P4-04 Multi-page Screen Spec and responsive intent | passed | `p4-04.md`, `p4-04-tests.log` |

## Verification
- `cargo test -p di-workbench --test direction`: 6 passed, 0 failed (`p4-01-tests.log`).
- `cargo test -p di-workbench --test tokens`: 5 passed, 0 failed (`p4-02-tests.log`).
- `cargo test -p di-design-ir --test design_ir`: 12 passed, 0 failed (`p4-03-tests.log`).
- `cargo test -p di-design-ir --test screen_spec`: 3 passed, 0 failed (`p4-04-tests.log`).
- `cargo test --workspace`: 42 test binaries, 76 tests passed, 0 failed (`p4-workspace-tests.log`).
- `validate_specs.py`, `validate_migrations.py`, `validate_quality_rules.py`, `validate_workspace_layout.py`: all PASS.

## Design decisions worth keeping
- Direction approval is refused for any actor id prefixed `agent:`; an agent can only `propose`. A superseded direction keeps its `approved_by`/`approved_at` snapshot.
- Token approval is a decision on the stored version, not a new immutable version; a new token id is counted among changed ids so its consumers appear in the impact list.
- Canonical IR hashing collapses whole floats to integers, so `700.0` and `700` produce the same `content_hash` and an unchanged document is refused as a duplicate version.
- Penpot remains the source of truth: the IR row stores a `penpot_ref` and provenance, never a copy of Penpot node payloads.
- Inferred interactions and motion keep `inferred` + `confidence`; an inferred motion without confidence is a blocker, not a warning.

## Limitations
- No external model vendors are configured; direction and token workflows are verified at service level with deterministic in-memory stores.
- There is no compiled desktop view for directions, tokens or screen specs in this repository; the service/domain contracts are what a view binds to.
- No Penpot write operation is part of Phase 4; real Penpot evidence stays in Phase 0.
- Responsive intent is detected by viewport comparison; breakpoint synthesis and transform matrices are out of scope for this phase.
