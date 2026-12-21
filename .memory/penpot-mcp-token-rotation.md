---
name: penpot-mcp-token-rotation
description: Live Penpot MCP runs need a current type=mcp access token; a stale token surfaces as "No Penpot instance connected for user token".
type: gotcha
---

# Rotating the live Penpot MCP token

The MCP bridge authenticates with a Penpot **access token of `type: "mcp"`**. If the
token on disk is stale, every call fails with:

```
No Penpot instance connected for user token. Please ensure that Penpot is connected
and that the MCP client connection is using the correct token.
```

**Why:** tokens are per-profile rows; deleting/recreating them (or creating a plain
token without `type: "mcp"`) leaves the helper holding a value the MCP service no
longer knows. The token itself is only readable from `get-access-tokens`, never from
a create response after the fact.

**How to apply:** rotation is now automatic. `LiveSession` (`prototypes/penpot-capability/live.py`) calls `current_mcp_token()` when a call reports `No Penpot instance connected for user token`, reads the `type: "mcp"` entry and rewrites the token file (0600). The endpoint is `POST /api/rpc/command/get-access-tokens` with `Cookie: auth-token=<session token>`; its body is transit-encoded (`[["^ ", "~:id", "~u<uuid>", "~:type", "mcp", "~:token", "<token>", …]]`), so strip both `~` and `~:` from field names when parsing. `create-access-token {"name": "...", "type": "mcp"}` makes one if none exists, but the token is unreadable after creation — only `get-access-tokens` reveals it. `create-mcp-token` / `get-mcp-token` do not exist (404).

Never commit the token; `/tmp/diw-penpot/` is outside the repository.

**Related:** [[penpot-openpage-is-async]]
