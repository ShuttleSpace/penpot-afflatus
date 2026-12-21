#!/usr/bin/env python3
"""Seeds the live Penpot page used by the Phase 5 live tests.

Creates page `DIW P5` if missing and makes sure the three fixtures the live tests
depend on exist there with their `diw_node_id` plugin data: `frame-p5-1`,
`rect-p5-1`, `text-p5-1`. Idempotent: existing fixtures are left untouched.
Prints a JSON summary; no token is printed.
"""
from __future__ import annotations

import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

JS = r"""
return (async () => {
  const file = penpot.currentFile;
  const pageName = "DIW P5";
  let page = file.pages.find(p => p.name === pageName);
  const out = { created_page: false, created: [] };
  if (!page) { page = penpot.createPage(); page.name = pageName; out.created_page = true; }
  await penpot.openPage(page);

  const find = (nid) => page.findShapes({}).find(
    s => s.getPluginData && s.getPluginData("diw_node_id") === nid);

  if (!find("frame-p5-1")) {
    const b = penpot.createBoard();
    b.name = "P5 Frame"; b.x = 0; b.y = 0; b.resize(320, 240);
    b.setPluginData("diw_node_id", "frame-p5-1");
    out.created.push("frame-p5-1");
  }
  if (!find("rect-p5-1")) {
    const r = penpot.createRectangle();
    r.name = "P5 Rect"; r.x = 20; r.y = 20; r.resize(120, 80);
    r.setPluginData("diw_node_id", "rect-p5-1");
    out.created.push("rect-p5-1");
  }
  if (!find("text-p5-1")) {
    const t = penpot.createText("DIW P5 fixture");
    t.name = "P5 Text"; t.x = 20; t.y = 130;
    t.setPluginData("diw_node_id", "text-p5-1");
    out.created.push("text-p5-1");
  }
  out.page = page.name;
  out.node_ids = page.findShapes({})
    .map(s => s.getPluginData ? s.getPluginData("diw_node_id") : null)
    .filter(Boolean).sort();
  return out;
})();
"""


def main() -> int:
    file_ref = (pathlib.Path("/tmp/diw-penpot/phase5-file-id.txt").read_text().strip())
    req = {"op": "execute", "file_ref": file_ref, "js": JS}
    proc = subprocess.run(
        [sys.executable, str(ROOT / "tests/penpot/live_bridge.py")],
        input=json.dumps(req), capture_output=True, text=True, timeout=300,
    )
    payload = json.loads(proc.stdout or "{}")
    print(json.dumps(payload, indent=2)[:2000])
    return 0 if payload.get("ok") else 1


if __name__ == "__main__":
    raise SystemExit(main())
