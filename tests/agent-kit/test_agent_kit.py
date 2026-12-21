"""P6-04 Skill contract, tool permission and host export tests.

Run with:
  .venv/bin/python -m unittest discover -s tests/agent-kit -v
"""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
KIT = ROOT / "docs" / "design-intelligence-workbench" / "agent-kit"
sys.path.insert(0, str(KIT))

import host_adapter as adapter  # noqa: E402


class ManifestSchemaTests(unittest.TestCase):
    def test_manifest_schema_tests(self) -> None:
        manifests = adapter.load_all_manifests()
        self.assertEqual(set(manifests), adapter.CORE_SKILLS | adapter.QUALITY_SKILLS)
        self.assertEqual(len(adapter.CORE_SKILLS), 10)
        validator = adapter.Draft202012Validator(adapter.schema())
        for skill_id, manifest in manifests.items():
            with self.subTest(skill=skill_id):
                validator.validate(manifest)
                self.assertTrue(manifest["host_neutral"])
                for field in ("inputs", "outputs", "capability_allowlist", "failure_states", "never_store"):
                    self.assertTrue(manifest[field], f"{skill_id}: {field} must not be empty")
                self.assertTrue(manifest["human_approval"].strip())
                self.assertNotIn("secrets", manifest["inputs"])
                self.assertNotIn("full_chat_transcript", manifest["outputs"])


class ToolAllowlistTests(unittest.TestCase):
    def test_tool_allowlist_tests(self) -> None:
        catalog = adapter.catalog_access()
        dp_tools = adapter.protocol_dp_tools()
        forbidden = adapter.forbidden_tools()
        for skill_id in adapter.skill_ids():
            tools = set(adapter.allowed_tools(skill_id))
            with self.subTest(skill=skill_id):
                self.assertTrue(tools)
                self.assertEqual(tools, {tool for tool in tools})
                di_tools = {tool for tool in tools if tool.startswith("di_")}
                penpot_tools = {tool for tool in tools if tool.startswith("dp_")}
                self.assertTrue(di_tools <= set(catalog))
                self.assertTrue(penpot_tools <= dp_tools)
                self.assertFalse(tools & forbidden)
                self.assertFalse(tools & adapter.HUMAN_ONLY_TOOLS)

        self.assertTrue(adapter.authorize("design-intake", "di_create_project", frozenset({"di_create_project"})))
        with self.assertRaises(PermissionError):
            adapter.authorize("design-intake", "di_export_handoff", frozenset({"di_export_handoff"}))
        with self.assertRaises(PermissionError):
            adapter.authorize("design-intake", "di_create_project", frozenset())
        self.assertIn("dp_approve_changeset", dp_tools)
        self.assertNotIn("dp_approve_changeset", catalog)


class HostExportRoundtripTests(unittest.TestCase):
    def test_host_export_roundtrip(self) -> None:
        export = adapter.export_host_neutral()
        encoded = json.dumps(export, sort_keys=True, ensure_ascii=False)
        reloaded = json.loads(encoded)
        self.assertTrue(adapter.validate_export(reloaded))
        self.assertEqual(adapter.canonical_digest(export), adapter.canonical_digest(reloaded))

        for host in ("cursor", "codex", "claude-code"):
            with self.subTest(host=host):
                config = adapter.render_host_config(host, reloaded)
                self.assertEqual(config["host"], host)
                for skill_id, binding in config["skills"].items():
                    self.assertEqual(set(binding["tool_bindings"]), set(adapter.allowed_tools(skill_id)))
                    self.assertTrue(all(name == target for name, target in binding["tool_bindings"].items()))

        tampered = json.loads(encoded)
        tampered["skills"][0]["tools"].append("di_execute_shell")
        with self.assertRaises(ValueError):
            adapter.validate_export(tampered)

        changed = json.loads(encoded)
        changed["skills"][0]["manifest"]["purpose"] = "changed meaning"
        with self.assertRaises(ValueError):
            adapter.validate_export(changed)


class ApprovalEscalationTests(unittest.TestCase):
    def test_approval_escalation_tests(self) -> None:
        for skill_id, manifest in adapter.load_all_manifests().items():
            with self.subTest(skill=skill_id):
                for tool in manifest["mutating_tools"]:
                    self.assertIn(tool, manifest["capability_allowlist"])
                    self.assertTrue(manifest["human_approval"].strip())
        for forbidden in ("dp_approve_changeset", "di_verify_observation"):
            for skill_id in adapter.skill_ids():
                with self.subTest(skill=skill_id, tool=forbidden):
                    self.assertNotIn(forbidden, adapter.allowed_tools(skill_id))
                    with self.assertRaises(PermissionError):
                        adapter.authorize(skill_id, forbidden, frozenset({forbidden}))


if __name__ == "__main__":
    unittest.main()
