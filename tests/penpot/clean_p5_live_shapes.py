#!/usr/bin/env python3
"""Removes the shapes the Phase 5 live tests leave behind on page `DIW P5`.

The live apply tests create `live-frame-<pid>` / `live-rect-<pid>` and `mcp-live-frame-<pid>` / `mcp-live-rect-<pid>` nodes every run
(they are matched by process id, so leftovers never break the assertions). This
script deletes them so the page stays at its three seeded fixtures. Idempotent.
"""
from __future__ import annotations

import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

JS = r"""
return (async () => {
  const page = penpot.currentFile.pages.find(p => p.name === "DIW P5");
  if (!page) return { removed: [], note: "page DIW P5 not found" };
  await penpot.openPage(page);
  const removed = [];
  for (const s of page.findShapes({})) {
    const nid = s.getPluginData ? s.getPluginData("diw_node_id") : null;
    if (nid && (nid.startsWith("live-frame-") || nid.startsWith("live-rect-") || nid.startsWith("mcp-live-frame-") || nid.startsWith("mcp-live-rect-"))) {
      removed.push(nid);
      s.remove();
    }
  }
  const left = page.findShapes({})
    .map(s => s.getPluginData ? s.getPluginData("diw_node_id") : null)
    .filter(Boolean).sort();
  return { removed, left };
})();
"""


def main() -> int:
    file_ref = pathlib.Path("/tmp/diw-penpot/phase5-file-id.txt").read_text().strip()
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
