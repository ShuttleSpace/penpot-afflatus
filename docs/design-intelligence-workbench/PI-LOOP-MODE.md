# Pi Loop Mode — workspace execution entrypoint

Open `penpot-afflatus/` as the Pi workspace. The full specification is in `docs/design-intelligence-workbench/`; product code is rooted directly at `penpot-afflatus/` (`project_root: "."` in `workspace-layout.json`). Verify with:

```bash
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/workspace_paths.py --require-project
```

Initialize a phase:

```bash
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/init-pi-loop-phase.py --phase 0
bash docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase 0 --self-test
```

Use `docs/design-intelligence-workbench/tooling/pi-loop-mode/README.md` for the complete sequence. The checker reads task manifests from the docs package and writes/reads Pi state from workspace-root `.pi/loop/`. Run one phase per loop, use `--until-done`, and require explicit user approval before advancing.
