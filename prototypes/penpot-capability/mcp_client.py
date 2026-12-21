"""Minimal MCP streamable-HTTP client (no third-party deps) for the Penpot MCP server."""
from __future__ import annotations
import json, os, urllib.request, urllib.error

class McpError(RuntimeError):
    pass

class McpClient:
    def __init__(self, url: str, timeout: int = 60):
        self.url = url
        self.timeout = timeout
        self.session_id: str | None = None
        self._id = 0

    def _post(self, payload: dict) -> tuple[int, dict | None, str]:
        self._id += 1
        payload = {"jsonrpc": "2.0", "id": self._id, **payload}
        data = json.dumps(payload).encode()
        req = urllib.request.Request(self.url, data=data, method="POST", headers={
            "Content-Type": "application/json",
            "Accept": "application/json, text/event-stream",
            **({"mcp-session-id": self.session_id} if self.session_id else {}),
        })
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as resp:
                sid = resp.headers.get("mcp-session-id")
                if sid:
                    self.session_id = sid
                body = resp.read().decode()
                status = resp.status
        except urllib.error.HTTPError as e:
            return e.code, None, e.read().decode()
        return status, self._parse_sse(body), body

    @staticmethod
    def _parse_sse(body: str) -> dict | None:
        if not body.strip():
            return None
        if body.lstrip().startswith("{"):
            return json.loads(body)
        for line in body.splitlines():
            if line.startswith("data:"):
                return json.loads(line[5:].strip())
        return None

    def initialize(self) -> dict:
        _, msg, raw = self._post({"method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "diw-phase0-probe", "version": "0"}}})
        if not msg or "result" not in msg:
            raise McpError(f"initialize failed: {raw[:400]}")
        self._notify("notifications/initialized")
        return msg["result"]

    def _notify(self, method: str) -> None:
        req = urllib.request.Request(self.url, data=json.dumps({"jsonrpc": "2.0", "method": method}).encode(),
                                     method="POST", headers={"Content-Type": "application/json",
                                                             "Accept": "application/json, text/event-stream",
                                                             **({"mcp-session-id": self.session_id} if self.session_id else {})})
        try:
            urllib.request.urlopen(req, timeout=self.timeout).read()
        except urllib.error.HTTPError:
            pass

    def list_tools(self) -> list[dict]:
        _, msg, raw = self._post({"method": "tools/list", "params": {}})
        if not msg or "result" not in msg:
            raise McpError(f"tools/list failed: {raw[:400]}")
        return msg["result"]["tools"]

    def call(self, name: str, arguments: dict | None = None) -> dict:
        status, msg, raw = self._post({"method": "tools/call", "params": {"name": name, "arguments": arguments or {}}})
        if msg is None:
            return {"transport_status": status, "isError": True, "raw": raw[:2000]}
        if "error" in msg:
            return {"transport_status": status, "isError": True, "rpc_error": msg["error"]}
        result = msg.get("result", {})
        texts = [c.get("text", "") for c in result.get("content", []) if isinstance(c, dict)]
        return {"transport_status": status, "isError": bool(result.get("isError")), "text": "\n".join(texts), "raw": result}
