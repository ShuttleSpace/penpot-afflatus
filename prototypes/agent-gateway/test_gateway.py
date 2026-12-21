from __future__ import annotations
import json, subprocess, sys, threading, time, unittest
from pathlib import Path
from gateway_proto import (ApplicationFacade, AuthError, AuthStore, FORBIDDEN_WORDS, IdempotencyConflict, IdempotencyStore,
                           LoopbackServer, MCP_TOOLS, cli_request, mcp_handle)

HERE = Path(__file__).resolve().parent

class T(unittest.TestCase):
    def setUp(self):
        self.auth = AuthStore(); self.idem = IdempotencyStore(); self.app = ApplicationFacade(self.auth, self.idem)
        self.token = self.auth.issue_token("cli-agent", "application.use_case", "project:p1", "di_list_projects", 60)
        self.server = LoopbackServer(self.app, self.auth).start()
        self.base = f"http://127.0.0.1:{self.server.port}"
    def tearDown(self): self.server.stop()

    def test_mcp_contract_and_shared_use_case(self):
        init = mcp_handle({"jsonrpc":"2.0","id":1,"method":"initialize"}, self.app, "cli-agent")
        self.assertEqual(init["result"]["serverInfo"]["name"], "diw-phase0-prototype")
        listed = mcp_handle({"jsonrpc":"2.0","id":2,"method":"tools/list"}, self.app, "cli-agent")
        names = [t["name"] for t in listed["result"]["tools"]]
        self.assertEqual(names, [t["name"] for t in MCP_TOOLS])
        for name in names:
            for bad in FORBIDDEN_WORDS: self.assertNotIn(bad, name.lower())
        key = "mcp-key-00000001"
        mcp = mcp_handle({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"di_list_projects","arguments":{"idempotency_key":key}}}, self.app, "cli-agent")
        mcp_result = json.loads(mcp["result"]["content"][0]["text"])["result"]
        cli = mcp_handle({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"di_list_projects","arguments":{"idempotency_key":"mcp-key-00000002"}}}, self.app, "cli-agent")
        self.assertEqual(mcp_result, json.loads(cli["result"]["content"][0]["text"])["result"])
        unknown = mcp_handle({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"execute_code","arguments":{}}}, self.app, "cli-agent")
        self.assertEqual(unknown["error"]["message"], "TOOL_NOT_ALLOWED")

    def test_cli_integration_and_loopback_only(self):
        cmd = [sys.executable, str(HERE / "gateway_proto.py"), "cli", "--base-url", self.base, "--idem-key", "cli-key-00000001", "--token-stdin"]
        self.assertNotIn(self.token, " ".join(cmd))
        p = subprocess.run(cmd, input=self.token + "\n", capture_output=True, text=True, timeout=10)
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        out = json.loads(p.stdout)
        self.assertEqual(out["status"], 200)
        self.assertEqual(out["body"]["result"]["projects"][0]["id"], "p1")
        self.assertTrue(self.base.startswith("http://127.0.0.1:"))
        self.assertNotIn(self.token, p.stdout + p.stderr)
        self.assertNotIn(self.token, self.base)
        self.assertNotIn(self.token, self.server.audit_text())

    def test_authorization_boundary(self):
        self.assertEqual(cli_request(self.base, None, "auth-key-0000001")[0], 401)
        wrong = self.auth.issue_token("other", "application.use_case", "project:p1", "di_get_project", 60)
        self.assertEqual(cli_request(self.base, wrong, "auth-key-0000002")[0], 401)
        expired = self.auth.issue_token("cli-agent", "application.use_case", "project:p1", "di_list_projects", -1)
        self.assertEqual(cli_request(self.base, expired, "auth-key-0000003")[0], 401)
        self.auth.revoke_token(self.token)
        self.assertEqual(cli_request(self.base, self.token, "auth-key-0000004")[0], 401)
        with self.assertRaises(AuthError):
            ApplicationFacade(AuthStore(), IdempotencyStore()).execute("nobody", "di_list_projects", {}, "direct-key-000001")

    def test_idempotency_replay_and_conflict(self):
        key = "idem-key-0000001"
        s1, r1 = cli_request(self.base, self.token, key, {})
        self.assertEqual(s1, 200); self.assertFalse(r1["replayed"])
        s2, r2 = cli_request(self.base, self.token, key, {})
        self.assertEqual(s2, 200); self.assertTrue(r2["replayed"]); self.assertEqual(r1["result"], r2["result"])
        before = self.app.executions
        s3, r3 = cli_request(self.base, self.token, key, {"different": True})
        self.assertEqual(s3, 409)
        self.assertEqual(r3["error"], "IDEMPOTENCY_KEY_REUSED")
        self.assertEqual(self.app.executions, before)

    def test_secret_scanning_and_log_redaction(self):
        cli_request(self.base, self.token, "scan-key-0000001", {})
        dumped = self.server.audit_text()
        self.assertNotIn(self.token, dumped)
        self.assertNotIn("Authorization", dumped)
        self.assertNotIn("Bearer", dumped.replace("Bearer <redacted>", ""))
        # The only allowed tool surface is the explicit MCP allowlist; no arbitrary path/sql/shell tool.
        for tool in MCP_TOOLS:
            self.assertTrue(tool["name"].startswith("di_"))
            self.assertFalse(any(w in tool["name"].lower() for w in FORBIDDEN_WORDS))

if __name__ == "__main__": unittest.main(verbosity=2)
