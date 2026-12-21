# Workspace Layout — fixed relative-path configuration

## Canonical layout

```text
penpot-afflatus/                         # Git + Cargo workspace + product source root
├── Cargo.toml / Cargo.lock              # created/maintained here
├── apps/ crates/ tests/ ...             # product source at this root
├── AGENTS.md / CLAUDE.md                # small host bootstrap
├── .cursor/rules/ / .claude/rules/      # host adapters
├── .pi/loop/                            # Pi runtime state
└── docs/
    └── design-intelligence-workbench/   # complete specification package
        ├── workspace-layout.json        # relative root settings; project_root = "."
        ├── AGENTS.md
        ├── scripts/
        ├── implementation/              # Phase 0–7 manifests
        └── contracts/ quality/ security/ design-ir/ ...
```

## Single source of path truth

`docs/design-intelligence-workbench/workspace-layout.json` is the only project-layout setting file. All paths are relative to the Git workspace root:

```json
{
  "schema_version": "1.0",
  "workspace_root": ".",
  "spec_root": "docs/design-intelligence-workbench",
  "project_root": ".",
  "cargo_manifest": "Cargo.toml"
}
```

The default `project_root` is `.`. This means the actual product source is the `penpot-afflatus/` directory itself. Do not search for `design-intell-*`, infer from Cargo manifests, or require source folders to exist before Phase 0. When a different relative layout is deliberately adopted, edit `project_root` in this JSON file; do not set environment variables.

## Rules

1. Install/merge the docs-first package so it resides at `penpot-afflatus/docs/design-intelligence-workbench/`.
2. Keep only the small root `AGENTS.md`, `CLAUDE.md` and Host adapter directories outside `docs/`.
3. Open `penpot-afflatus/` in the IDE and Pi.
4. `penpot-afflatus/` is Git root, Cargo root and product source root.
5. Product source task paths use `{{PROJECT_ROOT}}/`; with the default setting this resolves to workspace-root-relative paths such as `crates/domain/**` and `apps/workbench/**`.
6. Specification, scripts and task manifests stay under `docs/design-intelligence-workbench/`.
7. Pi state stays under workspace-root `.pi/loop/`.
8. Cargo manifest defaults to root `Cargo.toml`.
9. Python scripts require Python >= 3.10 and are invoked through `scripts/diw-python`. Python 3.14.10 is not required by these scripts.

## Normal commands (from penpot-afflatus root)

```bash
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/workspace_paths.py --require-project
bash docs/design-intelligence-workbench/scripts/diw-python -m pip install -r docs/design-intelligence-workbench/requirements-tools.txt
bash docs/design-intelligence-workbench/scripts/run-validation.sh
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/init-pi-loop-phase.py --phase 0
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase 0 --self-test
bash docs/design-intelligence-workbench/scripts/cargo-ohm.sh check --workspace --all-targets
```

## Diagnostics

```bash
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/workspace_paths.py --require-project
```

Expected: `PROJECT_ROOT=<absolute penpot-afflatus path>`, `PROJECT_ROOT_REL=.` and `PROJECT_ROOT_IS_WORKSPACE_ROOT=true`.
