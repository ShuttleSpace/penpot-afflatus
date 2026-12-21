#!/usr/bin/env python3
"""P0-05 tests: IR schema validation, real Penpot roundtrip, render comparison checklist."""
from __future__ import annotations

import copy
import json
import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(ROOT / "prototypes" / "penpot-capability"))
import jsonschema  # noqa: E402
import mapper as mapper_mod  # noqa: E402
from mapper import EVIDENCE, PenpotIRMapper, SCHEMA, cleanup, load_and_validate, validate_ir  # noqa: E402

SAMPLE = HERE / "sample-mobile-ir.json"


class T(unittest.TestCase):
    def test_ir_schema_validation(self):
        jsonschema.Draft202012Validator.check_schema(SCHEMA)
        ir = json.loads(SAMPLE.read_text())
        self.assertEqual(validate_ir(ir), [])
        self.assertEqual(len(ir["pages"]), 3)
        self.assertGreaterEqual(sum(len(p["screens"]) for p in ir["pages"]), 3)

        def mutate(fn) -> list[str]:
            bad = copy.deepcopy(ir)
            fn(bad)
            return validate_ir(bad)

        # JSON Schema negatives
        self.assertTrue(mutate(lambda d: d.update(ir_version="9")))
        self.assertTrue(mutate(lambda d: d["pages"].__delitem__(-1)))
        self.assertTrue(mutate(lambda d: d["tokens"].__setitem__(0, {"name": "color/brand", "type": "color", "value": "#fff"})))
        self.assertTrue(mutate(lambda d: d["pages"][0]["screens"][0]["nodes"][0].pop("text")))
        self.assertTrue(mutate(lambda d: next(n for p in d["pages"] for s in p["screens"] for n in s["nodes"] if n["type"] == "instance").pop("component")))
        self.assertTrue(mutate(lambda d: d["pages"][0]["screens"][0]["nodes"].append({"id": "x", "type": "bitmap", "name": "X", "x": 0, "y": 0})))
        # semantic negatives
        self.assertTrue(any("duplicate id" in e for e in mutate(lambda d: d["pages"][1]["screens"][0].update(id="scr-welcome"))))
        self.assertTrue(any("missing component" in e for e in mutate(lambda d: next(n for p in d["pages"] for s in p["screens"] for n in s["nodes"] if n["type"] == "instance").update(component="nope"))))
        self.assertTrue(any("does not exist" in e for e in mutate(lambda d: d["pages"][0]["screens"][0]["interactions"][0].update(target="nope"))))
        self.assertTrue(any("interaction node" in e for e in mutate(lambda d: d["pages"][0]["screens"][0]["interactions"][0].update(node="nope"))))
        self.assertTrue(any("unknown fill token" in e for e in mutate(lambda d: next(n for p in d["pages"] for s in p["screens"] for n in s["nodes"] if n["type"] == "rect").update(fill="color.nope"))))
        # valid file loads through helper
        self.assertEqual(load_and_validate(SAMPLE)["id"], "diw-mobile-sample")

    def _live(self):
        from live import LiveSession
        return LiveSession()

    def test_real_penpot_roundtrip(self):
        ir = load_and_validate(SAMPLE)
        with self._live() as s:
            try:
                cleanup(ir, s)
                m = PenpotIRMapper(s)
                report = m.apply(ir, report_path=EVIDENCE / "mapping-report.json")
                self.assertEqual(report["conflicts"], [], report["conflicts"])
                self.assertEqual(report["unmapped"], [])
                self.assertEqual(len(report["screens"]), 5)
                rb = m.readback(ir)
                (EVIDENCE / "roundtrip-readback.json").write_text(json.dumps(rb, ensure_ascii=False, indent=2) + "\n")
                self.assertEqual(sum(1 for p in rb["pages"] if p["found"]), 3)
                colors = {t["name"]: t["value"].lower() for t in ir["tokens"] if t["type"] == "color"}
                for page in ir["pages"]:
                    rb_page = next(p for p in rb["pages"] if p["name"] == page["name"])
                    self.assertTrue(rb_page["found"])
                    rb_screens = {s["id"]: s for s in rb_page["screens"]}
                    for screen in page["screens"]:
                        got = rb_screens[screen["id"]]
                        self.assertTrue(got["found"], screen["id"])
                        self.assertEqual(got["type"], "board")
                        nodes = {n["id"]: n for n in got["nodes"]}
                        self.assertEqual(set(nodes), {n["id"] for n in screen["nodes"]})
                        for n in screen["nodes"]:
                            g = nodes[n["id"]]
                            self.assertTrue(g["managed"], n["id"])
                            if n["type"] == "rect":
                                self.assertEqual(g["type"], "rectangle")
                                self.assertEqual(g["fill"], colors[n["fill"]])
                                self.assertAlmostEqual(g["width"], n["width"], delta=1)
                            elif n["type"] == "text":
                                self.assertEqual(g["type"], "text")
                                self.assertEqual(g["text"], n["text"])
                                self.assertEqual(g["fill"], colors[n["fill"]])
                            elif n["type"] == "instance":
                                self.assertEqual(g["type"], "board")
                                self.assertEqual(g["engineKind"], "instance")
                    for inter in screen["interactions"]:
                        hit = [it for it in got["interactions"] if it["node"] == inter["node"]
                               and it["trigger"] == inter["trigger"] and it["action"] == inter["action"]
                               and it["target"] == inter["target"]]
                        self.assertEqual(len(hit), 1, f"{screen['id']} interaction {inter}")
                # tokens and components
                self.assertEqual(len(rb["tokens"]), len(ir["tokens"]))
                for t in ir["tokens"]:
                    got = next(x for x in rb["tokens"] if x["name"] == t["name"])
                    self.assertEqual(str(got["value"]).lower(), str(t["value"]).lower())
                for c in ir["components"]:
                    self.assertTrue(any(x["name"] == c["name"] for x in rb["components"]), c["name"])

                # update mode: edit one IR text + add a user node under Welcome, re-apply
                board_js = """
                const walk = (s, cb) => { cb(s); if (s.children) s.children.forEach(c => walk(c, cb)); };
                let board = null;
                (penpot.currentPage.root.children || []).forEach(c => walk(c, s => {
                  if (!board && s.getPluginData("engine_id") === "scr-welcome") board = s;
                }));
                if (!board) throw new Error("welcome board missing");
                const u = penpot.createRectangle(); u.name = "User note"; u.resize(40, 20); u.x = 320; u.y = 500;
                u.fills = [{ fillColor: "#FFFFFF", fillOpacity: 1 }];
                board.appendChild(u);
                return { userNodeId: u.id, name: u.name };
                """
                # open Onboarding page first
                s.code("await penpot.openPage(penpot.currentFile.pages.find(p => p.name === 'Onboarding')); return {ok:true};")
                user = s.code(board_js)["result"]
                ir2 = copy.deepcopy(ir)
                w_title = next(n for n in ir2["pages"][0]["screens"][0]["nodes"] if n["id"] == "w-title")
                w_title["text"] = "Design with intent — updated"
                m2 = PenpotIRMapper(s)
                rep2 = m2.apply(ir2)
                self.assertEqual(rep2["conflicts"], [])
                rb2 = m2.readback(ir2)
                got_welcome = next(sc for p in rb2["pages"] for sc in p["screens"] if sc["id"] == "scr-welcome")
                self.assertEqual(next(n for n in got_welcome["nodes"] if n["id"] == "w-title")["text"], "Design with intent — updated")
                # no duplicated engine nodes
                engine_ids = [n["id"] for n in got_welcome["nodes"]]
                self.assertEqual(len(engine_ids), len(set(engine_ids)))
                # user node still exists unchanged and is counted as unmanaged child
                self.assertGreaterEqual(got_welcome["unmanagedChildren"], 1)
                js_check = """
                const walk = (s, cb) => { cb(s); if (s.children) s.children.forEach(c => walk(c, cb)); };
                let board = null;
                (penpot.currentPage.root.children || []).forEach(c => walk(c, s => {
                  if (!board && s.getPluginData("engine_id") === "scr-welcome") board = s;
                }));
                const u = (board.children || []).find(c => c.name === "User note");
                return { present: !!u, x: u && u.x, y: u && u.y, width: u && u.width, managed: u ? u.getPluginData("engine_managed") : null };
                """
                s.code("await penpot.openPage(penpot.currentFile.pages.find(p => p.name === 'Onboarding')); return {ok:true};")
                ucheck = s.code(js_check)["result"]
                self.assertTrue(ucheck["present"])
                self.assertEqual(ucheck["x"], 320)
                self.assertIn(ucheck["managed"], ("", None))
            finally:
                cleanup(ir, s)

    def test_render_comparison_checklist(self):
        ir = load_and_validate(SAMPLE)
        with self._live() as s:
            try:
                cleanup(ir, s)
                m = PenpotIRMapper(s)
                rep = m.apply(ir)
                self.assertEqual(rep["conflicts"], [])
                rb = m.readback(ir)
                report = m.render_compare(ir, rb)
                self.assertTrue(report["automated_checks_passed"],
                                json.dumps({"g": report["global_checks"],
                                            "fails": [(r["screenId"], {k: v for k, v in r["checks"].items() if not v})
                                                      for r in report["screens"] if not all(r["checks"].values())]}, indent=1))
                self.assertEqual(len(report["screens"]), 5)
                for row in report["screens"]:
                    for k, v in row["checks"].items():
                        self.assertTrue(v, f"{row['screenId']}: {k}")
                    self.assertTrue(row["manual_review"])
                    p = ROOT / row["png"]
                    self.assertTrue(p.is_file() and p.stat().st_size > 100)
                    self.assertEqual(p.read_bytes()[:8], b"\x89PNG\r\n\x1a\n")
                    self.assertAlmostEqual(row["pngWidth"], row["expectedWidth"], delta=1)
                    self.assertAlmostEqual(row["pngHeight"], row["expectedHeight"], delta=1)
                self.assertTrue(all(report["global_checks"].values()))
            finally:
                cleanup(ir, s)


if __name__ == "__main__":
    unittest.main(verbosity=2)
