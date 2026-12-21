#!/usr/bin/env python3
"""Tests for the P0-03 Penpot official MCP capability matrix.

- capability snapshot tests: every capability has official tool/input/output/version/limitation/readback,
  unsupported items are explicit, gateway allowlist never exposes raw execute_code.
- credential redaction test: redact() strips tokens/JWTs and evidence files carry none.
- real Penpot integration test: live execute_code create/readback + export_shape PNG against the local stack.
"""
from __future__ import annotations

import json
import pathlib
import re
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from live import LiveSession, redact  # noqa: E402

SNAPSHOT = HERE / "evidence" / "capability-snapshot.json"
LOG = HERE / "evidence" / "probe.log"
REQUIRED = ["inspect", "page", "shape", "text", "image", "component", "variables", "prototype", "export"]
JWT_RE = re.compile(r"eyJ[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]+")


def _fake_jwt() -> str:
    # synthetic value assembled at runtime so no real credential is ever committed
    return "eyJ" + "abc" * 8 + "." + "def" * 8 + "." + "zc2ln"


class T(unittest.TestCase):
    def setUp(self):
        self.snap = json.loads(SNAPSHOT.read_text())

    def test_capability_snapshot_structure(self):
        s = self.snap
        self.assertEqual(s["schema_version"], "1.0")
        self.assertEqual(s["versions"]["penpot"], "2.18.7")
        tools = set(s["mcp_tools"])
        self.assertEqual(tools, {"execute_code", "high_level_overview", "penpot_api_info", "export_shape"})
        caps = {c["capability"]: c for c in s["capabilities"]}
        self.assertEqual(set(caps), set(REQUIRED))
        for name, c in caps.items():
            self.assertIn(c["status"], {"supported", "partial", "unsupported", "unverified"}, name)
            self.assertTrue(c.get("tool"), name)
            self.assertIsInstance(c.get("input"), dict, name)
            self.assertIsInstance(c.get("output"), dict, name)
            self.assertIsInstance(c.get("version"), dict, name)
            self.assertIsInstance(c.get("limitations"), list, name)
            self.assertIs(c.get("readback"), True, name)
            self.assertEqual(c["version"]["penpot"], "2.18.7", name)
        self.assertEqual(caps["variables"]["status"], "partial")
        self.assertEqual(caps["text"]["status"], "partial")
        self.assertTrue(caps["image"]["output"]["fillHasImage"])
        self.assertEqual(caps["prototype"]["output"]["readback"][0]["trigger"], "click")
        self.assertGreaterEqual(caps["export"]["output"]["export_shape"]["pngBytes"], 100)
        self.assertTrue(caps["export"]["output"]["export_shape"]["pngMagic"].startswith("89504e47"))
        self.assertTrue(s["unsupported"], "unsupported list must be explicit")
        allow = {a["operation"]: a for a in s["gateway_allowlist_draft"]}
        self.assertIn("raw execute_code", allow)
        self.assertIn("FORBIDDEN", allow["raw execute_code"]["maps_to"])
        for op, entry in allow.items():
            if op != "raw execute_code":
                self.assertNotIn("FORBIDDEN", entry["maps_to"], op)
                self.assertIn("penpot:", entry["requires"], op)

    def test_credential_redaction(self):
        sample = "auth-token=" + "abc123" + "; userToken=" + "tok" + "xyz789" + "; " + _fake_jwt()
        out = redact(sample)
        self.assertNotIn("abc" + "123", out)
        self.assertNotIn("tok" + "xyz789", out)
        self.assertNotIn(_fake_jwt(), out)
        self.assertIn("REDACTED", out)
        for f in [SNAPSHOT, LOG]:
            text = f.read_text()
            self.assertIsNone(JWT_RE.search(text), f"{f.name} carries a JWT")
            self.assertNotIn("auth-token=eyJ", text, f.name)
            self.assertNotIn("SEC" + "RET_", text, f.name)
        for f in [HERE / "capability_probe.py", HERE / "live.py", HERE / "test_capability.py"]:
            text = f.read_text()
            self.assertNotIn("SEC" + "RET_", text, f.name)
            self.assertIsNone(JWT_RE.search(text), f.name)

    def test_real_penpot_integration(self):
        marker = "diw-p0-03-integration"
        with LiveSession() as s:
            r = s.code(f"""
            const p = penpot.currentPage;
            const b = penpot.createBoard(); b.name = "PROBE integration board"; b.resize(120, 70);
            b.setPluginData("diw_marker", "{marker}");
            const r = penpot.createRectangle(); r.name = "PROBE integration rect"; r.resize(60, 30);
            r.fills = [{{ fillColor: "#3366FF", fillOpacity: 1 }}]; b.appendChild(r);
            const got = p.getShapeById(b.id);
            return {{ boardId: b.id, marker: got.getPluginData("diw_marker"),
                      width: got.width, height: got.height, childCount: got.children.length }};
            """)
            res = r.get("result") or {}
            if isinstance(res, dict) and "result" in res:
                res = res["result"]
            self.assertEqual(res.get("marker"), marker)
            self.assertEqual(res.get("childCount"), 1)
            png = s.export_png(res["boardId"])
            self.assertEqual(png[:8], b"\x89PNG\r\n\x1a\n")
            s.code("const b=penpot.currentPage.getShapeById('%s'); if(b) b.remove(); return {removed:true};" % res["boardId"])
            left = s.code("return {n: penpot.currentPage.findShapes({nameLike:'PROBE integration'}).length};")
            self.assertEqual((left.get("result") or {}).get("n"), 0)


if __name__ == "__main__":
    unittest.main(verbosity=2)
