# Workspace Path Fix — V6.6

## User-reported failure
The resolver still tried to infer a product source folder from Cargo files or `design-intell-*` children. The actual repository has the core workspace at `Project/FrontEnd/penpot-afflatus` and may initially contain only `docs/`, before product source crates are scaffolded.

## Canonical resolution
- `docs/design-intelligence-workbench/workspace-layout.json` is the only layout setting.
- `project_root` is a workspace-relative path and defaults to `.`.
- Therefore `PROJECT_ROOT` is always the `penpot-afflatus/` root for this project.
- The resolver does not inspect child directory names or require Cargo.toml/source markers.
- No `workspace-layout.json 的 project_root 相对路径`, `显式 --workspace-root 参数` or `显式 --spec-dir 参数` environment variable is required.
- An optional one-off `--project-dir` CLI argument exists only for test/diagnostic scenarios; normal operation reads the JSON file.

## Python / mise distinction
The maintenance scripts accept Python >=3.10. The `mise WARN missing python@3.14.10` message is a separate repository/tool-version pin warning; it is not a workspace-path error. `diw-python` avoids executing the missing mise shim and selects an installed compatible interpreter. To remove the warning itself, either install the repository-pinned version with mise or remove/change the Python pin in the user's existing mise config; this package does not overwrite that config.

## Expected command
From the `penpot-afflatus/` root:

```bash
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/workspace_paths.py --require-project
```

Expected key output:

```text
PROJECT_ROOT=<absolute penpot-afflatus path>
PROJECT_ROOT_REL=.
PROJECT_ROOT_IS_WORKSPACE_ROOT=true
```
