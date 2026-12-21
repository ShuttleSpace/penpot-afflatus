# V6.5 Build Summary

This package fixes two issues observed in the user's real workspace:
1. `workspace_paths.py` reads the workspace-relative `project_root` from `workspace-layout.json`. The canonical value is `.`; no environment variable or source-directory discovery is needed.
2. Support scripts now use `scripts/diw-python`, which selects an installed Python >=3.10 and avoids a missing mise-pinned Python shim. The tooling does not require Python 3.14.10 specifically.

The package does not modify the user's existing mise.toml/.tool-versions.
