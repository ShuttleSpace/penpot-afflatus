"""Phase 0 MCP/CLI shared Application proof: grants, idempotency, loopback token handshake, allowlist."""
from __future__ import annotations
import argparse, datetime as dt, hashlib, json, secrets, sys, threading, time, urllib.request, urllib.error
from dataclasses import dataclass, field
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any

def utcnow() -> dt.datetime:
    return dt.datetime.now(dt.timezone.utc)

def canonical_hash(obj: Any) -> str:
    return hashlib.sha256(json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()).hexdigest()

class AuthError(PermissionError):
    pass

class IdempotencyConflict(RuntimeError):
    pass

@dataclass
class Grant:
    subject_id: str
    capability: str
    resource_scope: str
    action: str
    expires_at: dt.datetime
    revoked: bool = False

class AuthStore:
    def __init__(self):
        self.grants: list[Grant] = []
        self.tokens: dict[str, dict] = {}
        self.revoked_tokens: set[str] = set()

    def add_grant(self, subject_id: str, capability: str, resource_scope: str, action: str, ttl_seconds: int = 300) -> Grant:
        g = Grant(subject_id, capability, resource_scope, action, utcnow() + dt.timedelta(seconds=ttl_seconds))
        self.grants.append(g); return g

    def issue_token(self, subject_id: str, capability: str, resource_scope: str, action: str, ttl_seconds: int = 60) -> str:
        self.add_grant(subject_id, capability, resource_scope, action, ttl_seconds)
        token = "di_" + secrets.token_urlsafe(32)
        self.tokens[token] = {"subject_id": subject_id, "capability": capability, "resource_scope": resource_scope,
                              "action": action, "expires_at": utcnow() + dt.timedelta(seconds=ttl_seconds)}
        return token

    def authenticate(self, token: str | None) -> dict:
        if not token or token in self.revoked_tokens or token not in self.tokens:
            raise AuthError("UNAUTHENTICATED: missing or invalid loopback session token")
        session = self.tokens[token]
        if utcnow() >= session["expires_at"]:
            raise AuthError("UNAUTHENTICATED: session token expired")
        return session

    def authorize(self, subject_id: str, capability: str, resource_scope: str, action: str) -> None:
        for g in self.grants:
            if (not g.revoked and g.subject_id == subject_id and g.capability == capability
                    and g.action == action and g.resource_scope in (resource_scope, "*")
                    and utcnow() < g.expires_at):
                return
        raise AuthError(f"FORBIDDEN: no valid grant for {subject_id}/{capability}/{resource_scope}/{action}")

    def revoke_token(self, token: str) -> None:
        self.revoked_tokens.add(token)

@dataclass
class IdemRecord:
    request_hash: str
    status: str
    response: Any

class IdempotencyStore:
    def __init__(self):
        self.records: dict[tuple[str, str], IdemRecord] = {}
        self.lock = threading.Lock()

    def begin(self, scope: str, key: str, body: Any, contract_version: str = "v1") -> tuple[str, IdemRecord | None]:
        if not key or not (16 <= len(key) <= 128):
            raise ValueError("idempotency key must be 16..128 chars")
        h = canonical_hash({"scope": scope, "body": body, "contract_version": contract_version})
        with self.lock:
            rec = self.records.get((scope, key))
            if rec is None:
                self.records[(scope, key)] = IdemRecord(h, "in_progress", None)
                return h, None
            if rec.request_hash != h:
                raise IdempotencyConflict("IDEMPOTENCY_KEY_REUSED: same key with a different body")
            return rec.request_hash, rec

    def complete(self, scope: str, key: str, response: Any) -> None:
        with self.lock:
            rec = self.records[(scope, key)]
            rec.status = "succeeded"; rec.response = response

class ApplicationFacade:
    def __init__(self, auth: AuthStore, idempotency: IdempotencyStore):
        self.auth = auth; self.idem = idempotency
        self.projects = [{"id": "p1", "name": "Checkout Redesign"}, {"id": "p2", "name": "Research Board"}]
        self.executions = 0

    def execute(self, subject_id: str, operation: str, body: dict, idem_key: str, resource_scope: str = "project:p1") -> dict:
        self.auth.authorize(subject_id, "application.use_case", resource_scope, operation)
        scope = f"{subject_id}:{operation}:{resource_scope}"
        _, existing = self.idem.begin(scope, idem_key, body)
        if existing and existing.status == "succeeded":
            return {"replayed": True, "result": existing.response}
        if existing and existing.status == "in_progress":
            raise RuntimeError("IDEMPOTENCY_IN_PROGRESS")
        self.executions += 1
        if operation == "di_list_projects":
            result = {"projects": list(self.projects)}
        elif operation == "di_get_project":
            pid = body.get("project_id")
            found = next((p for p in self.projects if p["id"] == pid), None)
            if found is None: raise KeyError("NOT_FOUND")
            result = {"project": found}
        else:
            raise ValueError("UNSUPPORTED_OPERATION")
        self.idem.complete(scope, idem_key, result)
        return {"replayed": False, "result": result}

MCP_TOOLS = [
    {"name": "di_list_projects", "description": "List local projects via the shared Application Facade.",
     "inputSchema": {"type": "object", "additionalProperties": False, "properties": {}}},
    {"name": "di_get_project", "description": "Get one project via the shared Application Facade.",
     "inputSchema": {"type": "object", "additionalProperties": False, "required": ["project_id"], "properties": {"project_id": {"type": "string"}}}},
]
FORBIDDEN_WORDS = ("sql", "shell", "execute_code", "arbitrary_path", "fs_read", "terminal")

def mcp_handle(request: dict, facade: ApplicationFacade, subject_id: str) -> dict:
    rid = request.get("id")
    method = request.get("method")
    if method == "initialize":
        return {"jsonrpc": "2.0", "id": rid, "result": {"protocolVersion": "2025-03-26", "serverInfo": {"name": "diw-phase0-prototype", "version": "0.1.0"}, "capabilities": {"tools": {}}}}
    if method == "tools/list":
        return {"jsonrpc": "2.0", "id": rid, "result": {"tools": MCP_TOOLS}}
    if method == "tools/call":
        params = request.get("params", {})
        name = params.get("name")
        if name not in {t["name"] for t in MCP_TOOLS}:
            return {"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": "TOOL_NOT_ALLOWED"}}
        args = params.get("arguments", {})
        try:
            out = facade.execute(subject_id, name, args, args.get("idempotency_key", "0000000000000000"), "project:p1")
            return {"jsonrpc": "2.0", "id": rid, "result": {"content": [{"type": "text", "text": json.dumps(out, sort_keys=True)}], "isError": False}}
        except AuthError as exc:
            return {"jsonrpc": "2.0", "id": rid, "error": {"code": -32001, "message": str(exc)}}
    return {"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": "METHOD_NOT_FOUND"}}

class LoopbackServer:
    def __init__(self, facade: ApplicationFacade, auth: AuthStore):
        self.facade = facade; self.auth = auth
        self.audit: list[dict] = []
        outer = self
        class Handler(BaseHTTPRequestHandler):
            def log_message(self, fmt, *args):  # never log headers/tokens
                outer.audit.append({"kind": "http_access", "line": outer.redact(fmt % args)})
            def _send(self, code: int, body: dict):
                raw = json.dumps(body, sort_keys=True).encode()
                self.send_response(code); self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(raw))); self.end_headers(); self.wfile.write(raw)
            def do_POST(self):
                try:
                    length = int(self.headers.get("Content-Length", "0"))
                    body = json.loads(self.rfile.read(length) or b"{}")
                    token = self.headers.get("Authorization", "").removeprefix("Bearer ")
                    session = outer.auth.authenticate(token)
                    path = self.path.split("?", 1)[0]
                    if path != "/v1/projects":
                        self._send(404, {"error": "NOT_FOUND"}); return
                    key = self.headers.get("Idempotency-Key", "")
                    out = outer.facade.execute(session["subject_id"], "di_list_projects", body, key, "project:p1")
                    outer.audit.append({"kind": "request", "path": path, "subject": session["subject_id"], "status": 200})
                    self._send(200, out)
                except AuthError as exc:
                    outer.audit.append({"kind": "request", "path": self.path.split("?", 1)[0], "status": 401, "error": outer.redact(str(exc))})
                    self._send(401, {"error": outer.redact(str(exc))})
                except IdempotencyConflict as exc:
                    self._send(409, {"error": "IDEMPOTENCY_KEY_REUSED"})
                except Exception as exc:
                    self._send(400, {"error": outer.redact(str(exc))})
        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.port = self.httpd.server_address[1]
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
    @staticmethod
    def redact(text: str) -> str:
        # Redact any bearer-like token or di_ token in logs.
        import re
        text = re.sub(r"di_[A-Za-z0-9_\-]{8,}", "di_<redacted>", text)
        return re.sub(r"(?i)bearer\s+\S+", "Bearer <redacted>", text)
    def start(self): self.thread.start(); return self
    def stop(self): self.httpd.shutdown(); self.httpd.server_close(); self.thread.join(timeout=3)
    def audit_text(self): return json.dumps(self.audit, sort_keys=True)

def cli_request(base_url: str, token: str, key: str, body: dict | None = None) -> tuple[int, dict]:
    req = urllib.request.Request(base_url + "/v1/projects", data=json.dumps(body or {}).encode(), method="POST",
                                 headers={"Authorization": f"Bearer {token}", "Idempotency-Key": key, "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=5) as r:
            return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read())

if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("cli", nargs="?"); ap.add_argument("--base-url", required=True); ap.add_argument("--idem-key", required=True)
    ap.add_argument("--token-stdin", action="store_true")
    args = ap.parse_args()
    token = sys.stdin.read().strip() if args.token_stdin else ""
    status, payload = cli_request(args.base_url, token, args.idem_key)
    print(json.dumps({"status": status, "body": payload}, sort_keys=True))
    raise SystemExit(0 if status == 200 else 2)
