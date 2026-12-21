# Phase 5 — Penpot Gateway, ChangeSet, Approval & Baseline

## Outcome
All five Phase 5 tasks (P5-01…P5-05) are implemented in `crates/penpot` and verified.

## Deliverables
- `crates/penpot/src/{bridge,session,inspect,changeset,apply,review,baseline,snapshot,lib}.rs`
- `tests/penpot/live_bridge.py` — real Penpot MCP bridge used by gated live tests; `tests/penpot/seed_p5_fixtures.py` — idempotent fixture seeding for the live page `DIW P5`; `tests/penpot/clean_p5_live_shapes.py` — removes the `live-frame-*`/`live-rect-*` nodes a live apply leaves behind.
- Test suites: `p5_01_gateway.rs`, `p5_02_changeset.rs`, `p5_03_apply.rs`, `p5_04_review.rs`, `p5_05_baseline.rs` (17 tests total).
- Evidence: `docs/design-intelligence-workbench/implementation/evidence/phase-5/` including live logs.

## Verification
- `cargo test --workspace` exit 0 (log: `p5-workspace-tests.log`).
- Per-task logs all green: P5-01 3, P5-02 4, P5-03 4, P5-04 3, P5-05 3.
- Live Penpot 2.18.7 hosted on OrbStack Docker (`penpotapp/*:2.18`, `http://localhost:9001`): P5-01 read-only contract over the three seeded fixtures (`shapes=3`) and P5-03 full apply/verify/export (`live-frame-24825`, `new_frame_png=9526d0d5…`, unrelated shape unchanged).
- MCP token rotation is automatic: `LiveSession` re-reads the profile's current `type: "mcp"` token from `get-access-tokens` and rewrites `/tmp/diw-penpot/mcp-token.txt` (0600) when a call reports `No Penpot instance connected for user token`; verified by planting a stale value and running a live session (`p5-live-rotation.log`).
- Checker: `python3 docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase 5` → PASSED.

## Defects found by the live run (fixed)
- `penpot.openPage` is async; the synchronous navigation in `inspect_page` and `apply_operation_in_page` silently read/applied to the previously open page. Both now await the navigation inside one async body, and a missing page raises instead of silently reading the wrong one.
- The live page `DIW P5` had no fixtures, so the earlier live assertions only passed because they were reading Page 1. `tests/penpot/seed_p5_fixtures.py` now seeds them and the live test asserts the fixtures are on the requested page.
- The MCP token on disk was stale (`No Penpot instance connected for user token`); rotation from `get-access-tokens` is now automatic (see Verification).

## Limits
- Live tests require the Docker Penpot stack + headless Chromium + `.venv` and are auto-skipped unless `DIW_LIVE_PENPOT=1`; recorded fixture tests cover the deterministic contract.
- P5-05 verified against in-memory SQLite with all migrations; no external rights provider integration exists beyond local `SourcePolicy` rows.
- Live runs leave `live-frame-*`/`live-rect-*` shapes on `DIW P5`; `tests/penpot/clean_p5_live_shapes.py` removes them. Page state after the final run: only `frame-p5-1`, `rect-p5-1`, `text-p5-1`.

## Phase gate
Checker result `SCORE: 100 / TERMINAL_STATE: PASSED`. The user approved the Phase 5 gate on 2026-12-21 together with cleanup of the leftover shapes, automatic MCP-token rotation, and keeping the Docker Penpot stack for as long as the live tests need it.
