"""Host-neutral Skill manifest and tool-permission adapter.

The canonical Skill files stay under docs/design-intelligence-workbench/agent-kit/skills.
This module only derives tool bindings; it never grants a tool or changes a manifest.
"""

from __future__ import annotations

import hashlib
import json
import re
from pathlib import Path
from typing import Any

from jsonschema import Draft202012Validator

KIT_DIR = Path(__file__).resolve().parent
ROOT = KIT_DIR.parents[2]
SCHEMA_PATH = KIT_DIR / "skill.schema.json"
SKILLS_DIR = KIT_DIR / "skills"
PROTOCOL_PATH = ROOT / "docs" / "design-intelligence-workbench" / "contracts" / "protocol.md"
CATALOG_PATH = ROOT / "crates" / "mcp" / "src" / "catalog.rs"

CORE_SKILLS = frozenset({
    "anti-ai-design",
    "design-direction",
    "design-intake",
    "design-research",
    "design-review",
    "design-to-code",
    "handoff",
    "penpot-authoring",
    "penpot-review-loop",
    "screenshot-analysis",
})
QUALITY_SKILLS = frozenset({"quality-preflight", "quality-review"})
HOSTS = frozenset({"cursor", "codex", "claude-code"})

# Derived from docs/design-intelligence-workbench/contracts/protocol.md and
# docs/design-intelligence-workbench/agent-kit/tool-permissions.md.
TOOL_BY_CAPABILITY: dict[str, tuple[str, ...]] = {
    "project.read": ("di_list_projects", "di_get_project", "di_get_design_brief"),
    "design.search": ("di_search_design",),
    "design_ir.read": ("di_get_app", "di_get_screen", "di_get_flow", "di_get_pattern"),
    "research.read": ("di_get_evidence",),
    "evidence.read": ("di_get_evidence",),
    "brief.create": ("di_create_project",),
    "brief.update": ("di_update_design_brief",),
    "workflow.checkpoint.write": ("di_update_workflow_checkpoint",),
    "decision.propose": ("di_save_design_decision",),
    "reference_lock.propose": ("di_lock_references",),
    "review_issue.create": ("di_create_review_issue",),
    "review_issue.read": ("di_get_review_issues",),
    "handoff.read": ("di_get_handoff_manifest",),
    "asset.export": ("di_export_handoff",),
    "handoff.create": ("di_export_handoff",),
    "analysis_task.create": ("di_create_analysis_task",),
    "analysis_task.read": ("di_get_analysis_task",),
    "task.read": ("di_get_analysis_task",),
    "observation.submit": ("di_submit_analysis_result",),
    "penpot.sessions.read": ("dp_list_sessions",),
    "penpot.capabilities.read": ("dp_get_capabilities",),
    "penpot.file.inspect": ("dp_inspect_file",),
    "penpot.changeset.create": ("dp_create_changeset",),
    "penpot.changeset.read": ("dp_get_changeset",),
    "penpot.apply.request": ("dp_apply_changeset",),
}

# These are never available to an agent Skill, regardless of live grants.
HUMAN_ONLY_TOOLS = frozenset({"di_verify_observation", "dp_approve_changeset"})


def canonical_digest(payload: Any) -> str:
    """Return a stable SHA-256 of a JSON-serializable value."""
    encoded = json.dumps(payload, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return hashlib.sha256(encoded.encode("utf-8")).hexdigest()


def catalog_access() -> dict[str, str]:
    """Parse the static di_* catalog into {tool_name: Read|ControlledWrite}."""
    text = CATALOG_PATH.read_text(encoding="utf-8")
    access = {}
    for match in re.finditer(r'tool!\("([^"]+)",\s*"[^"]+",\s*([RW]),', text):
        access[match.group(1)] = "Read" if match.group(2) == "R" else "ControlledWrite"
    return access


def forbidden_tools() -> set[str]:
    text = CATALOG_PATH.read_text(encoding="utf-8")
    block = re.search(r"FORBIDDEN_TOOLS:\s*&\[&str\]\s*=\s*&\[(.*?)\];", text, re.S)
    if not block:
        raise AssertionError("FORBIDDEN_TOOLS not found in catalog.rs")
    return set(re.findall(r'"([^"]+)"', block.group(1)))


def protocol_dp_tools() -> set[str]:
    text = PROTOCOL_PATH.read_text(encoding="utf-8")
    line = next(line for line in text.splitlines() if line.startswith("`dp_list_sessions`"))
    return set(re.findall(r"`(dp_[a-z_]+)`", line))


def schema() -> dict[str, Any]:
    return json.loads(SCHEMA_PATH.read_text(encoding="utf-8"))


def skill_ids() -> list[str]:
    return sorted(path.parent.name for path in SKILLS_DIR.glob("*/skill.json"))


def load_manifest(skill_id: str) -> dict[str, Any]:
    """Load and validate one canonical Skill manifest."""
    if skill_id not in skill_ids():
        raise ValueError(f"unknown skill: {skill_id}")
    path = SKILLS_DIR / skill_id / "skill.json"
    manifest = json.loads(path.read_text(encoding="utf-8"))
    Draft202012Validator(schema()).validate(manifest)
    return manifest


def load_all_manifests() -> dict[str, dict[str, Any]]:
    return {skill_id: load_manifest(skill_id) for skill_id in skill_ids()}


def allowed_tools(skill_id: str) -> tuple[str, ...]:
    """Derive the maximum tool set from the manifest; this is not a grant."""
    manifest = load_manifest(skill_id)
    derived = {
        tool
        for capability in manifest["capability_allowlist"]
        for tool in TOOL_BY_CAPABILITY.get(capability, ())
    }
    denied = HUMAN_ONLY_TOOLS | forbidden_tools()
    return tuple(sorted(derived - denied))


def authorize(skill_id: str, tool: str, live_grants: frozenset[str] | set[str]) -> bool:
    """Authorize only the intersection of manifest allowlist and live grant."""
    if tool not in allowed_tools(skill_id):
        raise PermissionError(f"tool {tool} is not in skill {skill_id} allowlist")
    if tool not in live_grants:
        raise PermissionError(f"tool {tool} is not in the live grant")
    if tool in HUMAN_ONLY_TOOLS or tool in forbidden_tools():
        raise PermissionError(f"tool {tool} requires human approval or is forbidden")
    return True


def export_host_neutral() -> dict[str, Any]:
    """Export Skill contracts without host-specific settings or extra permissions."""
    skills = []
    for skill_id in skill_ids():
        manifest = load_manifest(skill_id)
        skills.append({
            "skill_id": skill_id,
            "manifest_sha256": canonical_digest(manifest),
            "manifest": manifest,
            "tools": list(allowed_tools(skill_id)),
        })
    return {
        "adapter_version": "1.0.0",
        "permission_model": "manifest-allowlist-intersection-live-grant",
        "skills": skills,
    }


def render_host_config(host: str, export: dict[str, Any]) -> dict[str, Any]:
    """Render a host binding; it only names tools already present in the export."""
    if host not in HOSTS:
        raise ValueError(f"unsupported host: {host}")
    return {
        "host": host,
        "skills": {
            row["skill_id"]: {
                "tool_bindings": {tool: tool for tool in row["tools"]},
                "manifest_sha256": row["manifest_sha256"],
            }
            for row in export["skills"]
        },
    }


def validate_export(export: dict[str, Any]) -> bool:
    """Reject any export that adds, removes or alters a Skill or tool."""
    if export.get("adapter_version") != "1.0.0":
        raise ValueError("unsupported adapter version")
    if export.get("permission_model") != "manifest-allowlist-intersection-live-grant":
        raise ValueError("unexpected permission model")
    expected = export_host_neutral()
    if canonical_digest(export) != canonical_digest(expected):
        raise ValueError("export differs from canonical Skill contracts")
    return True
