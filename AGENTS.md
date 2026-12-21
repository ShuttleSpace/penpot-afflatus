# Repository Agent Entry — penpot-afflatus

The normative project rules are in `docs/design-intelligence-workbench/AGENTS.md` and the quality standards under `docs/design-intelligence-workbench/quality/`.

- `penpot-afflatus/` is the canonical Git/Cargo workspace root.
- The full specification stays under `docs/design-intelligence-workbench/`.
- Product source root is fixed to the `penpot-afflatus/` workspace root by `docs/design-intelligence-workbench/workspace-layout.json` (`project_root: "."`). No environment variable or folder-name inference is used.
- Task source paths use `{{PROJECT_ROOT}}/`; resolve this placeholder from `PROJECT_ROOT` printed by the path resolver before editing.
- Pi state lives in the workspace-root `.pi/loop/`.
- Use the `diw-python` launcher for support scripts. Python >=3.10 is sufficient; the tooling does not require the mise-pinned Python 3.14.10.

Read `docs/design-intelligence-workbench/AGENTS.md` before any non-trivial task. Do not duplicate or weaken its rules.
