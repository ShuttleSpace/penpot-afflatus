"""Create a throwaway account on the local self-hosted Penpot and store its session token outside the repo."""
from __future__ import annotations
import json, os, pathlib, urllib.request, urllib.error

sys_path = pathlib.Path(__file__).resolve().parent
import sys; sys.path.insert(0, str(sys_path))
from transit import decode

BASE = os.environ.get("PENPOT_BASE", "http://localhost:9001")
EMAIL = "diw-probe@example.invalid"
PASSWORD = os.environ.get("PENPOT_PROBE_PASSWORD") or "Diw-Probe-2026!"
OUT = pathlib.Path(os.environ.get("PENPOT_TOKEN_FILE", "/tmp/diw-penpot-token.json"))

def rpc(cmd: str, body: dict | None = None, token: str | None = None):
    req = urllib.request.Request(f"{BASE}/api/rpc/command/{cmd}",
                                 data=json.dumps(body or {}).encode(), method="POST",
                                 headers={"Content-Type": "application/json",
                                          **({"Authorization": f"Token {token}"} if token else {})})
    with urllib.request.urlopen(req, timeout=30) as r:
        return r.status, r.headers.get_all("Set-Cookie") or [], decode(json.loads(r.read().decode()))

def main() -> int:
    try:
        status, cookies, body = rpc("login-with-password", {"email": EMAIL, "password": PASSWORD})
        profile = body
    except urllib.error.HTTPError:
        _, _, prepared = rpc("prepare-register-profile", {"email": EMAIL, "password": PASSWORD, "fullname": "DIW Phase0 Probe"})
        status, cookies, profile = rpc("register-profile", {"token": prepared["token"], "accept-newsletter-updates": False})
    token = None
    for c in cookies:
        if c.startswith("auth-token="):
            token = c.split(";", 1)[0].split("=", 1)[1]
    if not token:
        raise SystemExit(f"no auth-token cookie; status={status} body={str(profile)[:200]}")
    OUT.write_text(json.dumps({"email": EMAIL, "token": token, "profile_id": profile.get("id")}, indent=2))
    os.chmod(OUT, 0o600)
    print(f"OK status={status} profile={profile.get('id')} token_written={OUT} token_len={len(token)}")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
