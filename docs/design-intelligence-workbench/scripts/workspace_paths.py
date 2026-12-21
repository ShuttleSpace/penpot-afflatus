#!/usr/bin/env python3
"""Resolve the canonical penpot-afflatus workspace and project roots.

All layout values are read from docs/design-intelligence-workbench/workspace-layout.json
and are relative to the Git workspace root. The default project_root is ".".
No environment variables or product-directory name heuristics are required.
"""
from __future__ import annotations
import argparse
import json
import subprocess
from pathlib import Path
from typing import Optional

DEFAULT_SPEC_REL = Path("docs/design-intelligence-workbench")
SPEC_MARKERS = ("AGENTS.md", "implementation", "scripts", "tooling")
LAYOUT_FILE = "workspace-layout.json"


def _git_root(start: Path) -> Optional[Path]:
    try:
        result = subprocess.run(
            ["git", "-C", str(start), "rev-parse", "--show-toplevel"],
            check=True, capture_output=True, text=True,
        )
        root = Path(result.stdout.strip()).resolve()
        return root if root.is_dir() else None
    except (FileNotFoundError, subprocess.CalledProcessError):
        return None


def resolve_spec_dir(workspace_root: Path, explicit: Optional[str] = None) -> Path:
    candidate = Path(explicit).expanduser() if explicit else workspace_root / DEFAULT_SPEC_REL
    if not candidate.is_absolute():
        candidate = workspace_root / candidate
    candidate = candidate.resolve()
    try:
        candidate.relative_to(workspace_root.resolve())
    except ValueError as exc:
        raise RuntimeError(f"Spec directory escapes workspace root: {candidate}") from exc
    missing = [marker for marker in SPEC_MARKERS if not (candidate / marker).exists()]
    if missing:
        raise RuntimeError(f"Invalid spec directory {candidate}; missing {missing}")
    return candidate


def _is_workspace(root: Path) -> bool:
    try:
        resolve_spec_dir(root)
        return True
    except RuntimeError:
        return False


def resolve_workspace_root(start: Optional[Path] = None, explicit: Optional[str] = None) -> Path:
    if explicit:
        candidate = Path(explicit).expanduser().resolve()
        if not candidate.is_dir() or not _is_workspace(candidate):
            raise RuntimeError(
                f"Workspace root {candidate} is invalid; expected docs/design-intelligence-workbench/"
            )
        return candidate
    start_path = (start or Path(__file__).resolve()).expanduser().resolve()
    if start_path.is_file():
        start_path = start_path.parent
    git_root = _git_root(start_path)
    if git_root and _is_workspace(git_root):
        return git_root
    for candidate in (start_path, *start_path.parents):
        if candidate.is_dir() and _is_workspace(candidate):
            return candidate.resolve()
    raise RuntimeError(
        "Cannot locate penpot-afflatus workspace. Expected docs/design-intelligence-workbench/ "
        "containing AGENTS.md, implementation/, scripts/ and tooling/."
    )


def _load_layout(workspace_root: Path) -> dict:
    spec = resolve_spec_dir(workspace_root)
    config_path = spec / LAYOUT_FILE
    if not config_path.is_file():
        raise RuntimeError(f"Missing workspace layout config: {config_path}")
    try:
        data = json.loads(config_path.read_text(encoding="utf-8"))
    except Exception as exc:
        raise RuntimeError(f"Invalid JSON in {config_path}: {exc}") from exc
    if data.get("schema_version") != "1.0":
        raise RuntimeError(f"Unsupported workspace layout schema_version in {config_path}")
    project_rel = data.get("project_root")
    if not isinstance(project_rel, str) or not project_rel.strip():
        raise RuntimeError(f"workspace-layout.json must define a non-empty relative project_root")
    if Path(project_rel).is_absolute():
        raise RuntimeError("workspace-layout.json project_root must be relative to the workspace root")
    return data


def resolve_product_dir(
    workspace_root: Path,
    explicit: Optional[str] = None,
    required: bool = False,
) -> Optional[Path]:
    """Resolve project_root from the relative workspace-layout.json setting.

    `--project-dir` is an optional command-line override for diagnostics/tests.
    Normal operation reads project_root='.' from workspace-layout.json.
    """
    root = workspace_root.resolve()
    layout = _load_layout(root)
    raw = explicit if explicit is not None else layout["project_root"]
    candidate = Path(raw).expanduser()
    if candidate.is_absolute():
        raise RuntimeError("Project directory must be a workspace-relative path; use '.' for workspace root")
    candidate = (root / candidate).resolve()
    try:
        candidate.relative_to(root)
    except ValueError as exc:
        raise RuntimeError(f"Project directory escapes workspace root: {candidate}") from exc
    if not candidate.is_dir():
        if required:
            raise RuntimeError(f"Configured project directory does not exist: {candidate}")
        return None
    return candidate


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--workspace-root", help="optional explicit workspace root; normally auto-detected from Git")
    parser.add_argument("--spec-dir", help="optional relative specification path; normally docs/design-intelligence-workbench")
    parser.add_argument("--project-dir", help="optional relative one-off override; normal setting is workspace-layout.json")
    parser.add_argument("--require-project", action="store_true")
    args = parser.parse_args()
    root = resolve_workspace_root(Path(__file__).resolve(), args.workspace_root)
    spec = resolve_spec_dir(root, args.spec_dir)
    project = resolve_product_dir(root, args.project_dir, args.require_project)
    print(f"WORKSPACE_ROOT={root}")
    print(f"SPEC_ROOT={spec}")
    print(f"PROJECT_ROOT={project if project else 'NOT_FOUND'}")
    print(f"PROJECT_ROOT_REL={project.relative_to(root).as_posix() if project else 'NOT_FOUND'}")
    print(f"PROJECT_ROOT_IS_WORKSPACE_ROOT={'true' if project == root else 'false'}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except RuntimeError as error:
        raise SystemExit(f"ERROR: {error}")
