#!/usr/bin/env python3
"""JSON bridge between the Rust Penpot gateway and the live Penpot MCP plugin.

Reads one JSON request on stdin: {"op": "execute"|"version"|"export", "file_ref": "...", "js": "...", "arg": "..."}
Writes one JSON answer on stdout: {"ok": bool, "result": {...}, "log": "", "error": ""}.
Credential files live outside the repository; nothing here prints a token.
"""
from __future__ import annotations

import hashlib
import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "prototypes" / "penpot-capability"))


def main() -> int:
    try:
        req = json.load(sys.stdin)
    except Exception as e:  # noqa: BLE001
        print(json.dumps({"ok": False, "error": f"bad request: {e}"}))
        return 0
    op = req.get("op", "execute")
    file_ref = req.get("file_ref", "")
    js = req.get("js", "")
    arg = req.get("arg", "")
    try:
        from live import LiveSession, redact

        with LiveSession(fid=file_ref or None) as session:
            if op == "version":
                payload = session.code("return {penpot: penpot.version};")
                result = payload.get("result", {})
                print(json.dumps({"ok": True, "result": result, "log": ""}))
                return 0
            if op == "export":
                data = session.export_png(arg)
                result = {"sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)}
                print(json.dumps({"ok": True, "result": result, "log": ""}))
                return 0
            payload = session.code(js)
            result = payload.get("result", payload)
            log = redact(str(payload.get("log", "")))
            print(json.dumps({"ok": True, "result": result, "log": log}))
            return 0
    except Exception as e:  # noqa: BLE001
        try:
            from live import redact
        except Exception:  # noqa: BLE001
            def redact(text: str) -> str:  # noqa: E306
                return text
        print(json.dumps({"ok": False, "error": redact(str(e))[:2000]}))
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
