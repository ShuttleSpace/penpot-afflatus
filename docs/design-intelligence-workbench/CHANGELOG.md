# Changelog

## V6.4 — docs-first package layout

- Moved the complete specification tree beneath `docs/design-intelligence-workbench/`.
- Kept only small workspace-root `AGENTS.md`, `CLAUDE.md`, `.cursor/rules/` and `.claude/rules/` bootstrap adapters.
- Updated task `allowed_paths` in both JSON and Markdown to use workspace-root-relative `docs/design-intelligence-workbench/...` paths for spec assets and `{{PROJECT_ROOT}}/...` for product source.
- Updated Pi initializer/checker, Ohm wrapper and validators to find the docs package from any nested working directory.
- Kept Pi runtime state at workspace-root `.pi/loop/`; it is not bundled as a root runtime directory.
- Added synthetic docs-first integration tests.

## V6.3 and earlier

See `reference/v5.1/` and `reference/v4/` for preserved historical source packages and reconciliation records.


## V6.5 — Workspace-root detection and Python launcher
- Product source may live in the penpot-afflatus root or an explicitly/automatically discovered nested directory.
- Task source paths use `{{PROJECT_ROOT}}/` placeholders, resolved before edits.
- Added `scripts/diw-python` to use any installed Python >=3.10 without depending on a missing mise shim pin.
- Updated Ohm, Pi and validation wrappers and expanded integration tests for root/nested/explicit layouts.
