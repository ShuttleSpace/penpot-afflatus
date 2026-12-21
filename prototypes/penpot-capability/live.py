"""Live connection helper for the local self-hosted Penpot 2.18.7 + official MCP plugin bridge.

Secrets stay outside the repository: the session cookie is read from
PENPOT_TOKEN_FILE (default /tmp/diw-penpot-token.json) and the MCP access token
from PENPOT_MCP_TOKEN_FILE (default /tmp/diw-penpot/mcp-token.txt).  File/project
ids default to /tmp/diw-penpot/file-id.txt and PENPOT_PROJECT_ID.  Nothing here
prints a token.  When the token on disk is stale the session re-reads the
profile's current `type: "mcp"` token from `get-access-tokens` and rewrites the
token file (0600) — see `current_mcp_token`.
"""
from __future__ import annotations

import base64
import contextlib
import json
import os
import pathlib
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from mcp_client import McpClient  # noqa: E402

BASE = os.environ.get("PENPOT_BASE", "http://localhost:9001")
PROJECT_ID = os.environ.get("PENPOT_PROJECT_ID", "83d42b2e-c491-8073-8009-202deb81cd59")
CHROME = os.environ.get(
    "PENPOT_CHROME",
    "/Users/humphrey/Library/Caches/ms-playwright/chromium-1248/chrome-mac-arm64/"
    "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
)


def _read(path: str, default: str | None = None) -> str:
    p = pathlib.Path(path)
    if p.is_file():
        return p.read_text().strip()
    if default is not None:
        return default
    raise SystemExit(f"missing secret/config file: {path}")


def file_id(explicit: str | None = None) -> str:
    return explicit or os.environ.get("PENPOT_FILE_ID") or _read("/tmp/diw-penpot/file-id.txt")


def current_mcp_token(auth_token: str, base: str = BASE) -> str:
    """Reads the live `type: "mcp"` access token from the profile.

    Penpot only reveals a token here, never in the create response, so rotation
    has to come from this endpoint. The body is transit-encoded JSON:
    [["^ ", "~:id", "~u<uuid>", "~:type", "mcp", "~:token", "<token>", ...], ...]
    """
    import urllib.request

    req = urllib.request.Request(
        f"{base}/api/rpc/command/get-access-tokens",
        data=b"{}",
        method="POST",
        headers={"Cookie": f"auth-token={auth_token}", "Content-Type": "application/json"},
    )
    rows = json.loads(urllib.request.urlopen(req, timeout=30).read().decode())
    for row in rows:
        fields = {}
        for i in range(1, len(row) - 1, 2):
            fields[str(row[i]).lstrip("~:")] = row[i + 1]
        if fields.get("type") == "mcp" and fields.get("token"):
            return str(fields["token"])
    raise SystemExit("no type=mcp access token for this profile; create one in Penpot settings")


class LiveSession:
    """Opens the Penpot workspace in headless Chromium so the MCP plugin connects."""

    def __init__(self, fid: str | None = None, base: str = BASE, project: str = PROJECT_ID):
        self.base = base
        self.project = project
        self.fid = file_id(fid)
        self.auth_token = json.loads(_read(os.environ.get("PENPOT_TOKEN_FILE", "/tmp/diw-penpot-token.json")))["token"]
        self.mcp_token_file = pathlib.Path(
            os.environ.get("PENPOT_MCP_TOKEN_FILE", "/tmp/diw-penpot/mcp-token.txt")
        )
        self.mcp_token = _read(str(self.mcp_token_file))
        self._pw = None
        self._browser = None
        self.page = None
        self.client: McpClient | None = None

    def __enter__(self) -> "LiveSession":
        from playwright.sync_api import sync_playwright

        self._pw = sync_playwright().start()
        self._browser = self._pw.chromium.launch(executable_path=CHROME, headless=True)
        ctx = self._browser.new_context(viewport={"width": 1600, "height": 1000})
        ctx.add_cookies([{
            "name": "auth-token", "value": self.auth_token,
            "domain": "localhost", "path": "/", "httpOnly": False, "secure": False,
        }])
        self.page = ctx.new_page()
        self.page.goto(
            f"{self.base}/#/workspace/{self.project}/{self.fid}",
            wait_until="domcontentloaded", timeout=60000,
        )
        for _ in range(30):
            if self.page.evaluate("()=>document.querySelectorAll('[class*=toolbar-mcp]').length") > 0:
                break
            time.sleep(2)
        else:
            raise RuntimeError("MCP toolbar never appeared; plugin bridge is not connected")
        self._connect()
        return self

    def rotate_token(self) -> None:
        """Re-reads the profile's current mcp token into the token file (0600)."""
        self.mcp_token = current_mcp_token(self.auth_token, self.base)
        self.mcp_token_file.parent.mkdir(parents=True, exist_ok=True)
        fd = os.open(self.mcp_token_file, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "w") as fh:
            fh.write(self.mcp_token + "\n")

    def _connect(self) -> None:
        # wait until the plugin's MCP status is actually connected (the toolbar DOM can render
        # before the plugin websocket handshake finishes)
        last_err = ""
        rotated = False
        for _ in range(25):
            time.sleep(2)
            try:
                self.client = McpClient(f"{self.base}/mcp/stream?userToken={self.mcp_token}", timeout=180)
                self.client.initialize()
                probe = self.client.call("execute_code", {"code": "return {diw_ready: true};"})
                if not probe.get("isError") and "diw_ready" in (probe.get("text") or ""):
                    return
                last_err = str(probe.get("text") or probe.get("rpc_error") or "not ready")[:200]
            except Exception as e:  # noqa: BLE001
                last_err = str(e)[:200]
            if "No Penpot instance connected" in last_err and not rotated:
                # stale token on disk: take the profile's current one and retry the wait
                rotated = True
                self.rotate_token()
                last_err = ""
        raise RuntimeError(f"MCP plugin did not become ready: {last_err}")

    def __exit__(self, *exc) -> None:
        with contextlib.suppress(Exception):
            if self._browser:
                self._browser.close()
        with contextlib.suppress(Exception):
            if self._pw:
                self._pw.stop()

    def code(self, js: str) -> dict:
        """Runs JS in the Penpot plugin context; returns the decoded {result, log} payload."""
        r = self.client.call("execute_code", {"code": js})
        if r.get("isError"):
            raise RuntimeError(f"execute_code failed: {r.get('text') or r.get('rpc_error')}")
        text = (r.get("text") or "").strip()
        try:
            payload = json.loads(text)
        except json.JSONDecodeError:
            raise RuntimeError(f"execute_code returned non-JSON: {text[:400]}")
        if isinstance(payload, dict) and payload.get("error"):
            raise RuntimeError(f"plugin error: {payload['error']}")
        return payload

    def export_png(self, shape_id: str) -> bytes:
        r = self.client.call("export_shape", {"shapeId": shape_id, "format": "png", "mode": "shape"})
        if r.get("isError"):
            raise RuntimeError(f"export_shape failed: {r.get('text')}")
        return base64.b64decode(r["raw"]["content"][0]["data"])

    def version_line(self) -> str:
        js = """
        const out = {};
        try { out.penpot = penpot.version; } catch (e) { out.penpot = "ERR:" + e.message; }
        try { out.file = penpot.currentFile.name; } catch (e) { out.file = "ERR:" + e.message; }
        try { out.revn = penpot.currentFile.revn; } catch (e) { out.revn = "ERR:" + e.message; }
        return out;
        """
        r = self.code(js)
        v = r.get("result", {})
        tools = [t["name"] for t in self.client.list_tools()]
        return f"penpot={v.get('penpot')} file={v.get('file')} revn={v.get('revn')} mcp_tools={','.join(tools)}"


def redact(text: str) -> str:
    """Strips token-like values (JWT, auth-token=, userToken=) from evidence text."""
    import re

    text = re.sub(r"userToken=[^&\s\"']+", "userToken=[REDACTED]", text)
    text = re.sub(r"auth-token=[^;\s\"']+", "auth-token=[REDACTED]", text)
    text = re.sub(r"eyJ[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]+", "[REDACTED_JWT]", text)
    return text
