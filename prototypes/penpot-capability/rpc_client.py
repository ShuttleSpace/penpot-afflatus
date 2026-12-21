"""Penpot HTTP RPC client (transit+json), session token read from a file outside the repo."""
from __future__ import annotations
import json, os, pathlib, sys, urllib.error, urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from transit import decode

BASE = os.environ.get("PENPOT_BASE", "http://localhost:9001")
TOKEN_FILE = pathlib.Path(os.environ.get("PENPOT_TOKEN_FILE", "/tmp/diw-penpot-token.json"))


def token() -> str:
    return json.loads(TOKEN_FILE.read_text())["token"]


def rpc(cmd: str, body: dict | None = None, *, auth: bool = True) -> tuple[int, object]:
    req = urllib.request.Request(
        f"{BASE}/api/rpc/command/{cmd}",
        data=json.dumps(body or {}).encode(), method="POST",
        # Penpot reads the session from the auth-token cookie; an Authorization header is ignored.
        headers={"Content-Type": "application/json", **({"Cookie": f"auth-token={token()}"} if auth else {})},
    )
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            raw = r.read().decode()
            return r.status, decode(json.loads(raw)) if raw.strip() else None
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode()[:800]
