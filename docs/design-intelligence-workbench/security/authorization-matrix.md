# Authorization Matrix — V6 normative

## Principal model
`Actor` is one of `human_user`, `agent_host`, `engine_service`, `system_job`, `source_adapter`, `penpot_gateway`. `CapabilityGrant` binds subject + capability + resource scope + action set + expiry + issuer. Default is deny. Grants are revocable and auditable.

## Capability matrix
| Resource / action | Human user | Agent Host | System job | Penpot Gateway |
|---|---|---|---|---|
| Read project/brief | own workspace | explicit project grant | task-scoped | only mapped project context |
| Write brief / decision | yes | propose; approval required for lock/final | no | no |
| Read eligible local reference | yes | project+purpose scoped | task scoped | no |
| Import user-selected asset | yes | request only; explicit user path selection | process approved manifest | no |
| OCR / analyze transient | yes | request through task | only if policy allows | no |
| Persist binary / cache / index / embed / export | explicit policy + user grant | request only | policy-enforced | no |
| Create Penpot ChangeSet | yes | propose typed operations | no | compile after validation |
| Approve Penpot ChangeSet | human only | never self-approve | no | no |
| Apply approved ChangeSet | may trigger | may request | gateway only | exact approved hash |
| Modify SourcePolicy | human review only | cannot | expiry enforcement may restrict only | no |
| Delete asset / purge derivatives | yes, explicit | request only | execute policy-approved deletion | no |
| Grant/revoke capability | human | no | revoke on expiry only | no |

## Enforcement algorithm
1. Authenticate actor (local user session or MCP transport identity).
2. Resolve resource and tenant/workspace scope.
3. Resolve requested action and purpose.
4. Find unexpired explicit grant matching actor/capability/resource; deny on absence or ambiguity.
5. For source-derived resources, evaluate captured and current SourcePolicy intersection; current restrictions always win. Historical snapshot explains prior processing but does not override revocation.
6. Validate lifecycle, optimistic version, content hash and preconditions.
7. Execute inside Application; record AuditEvent in same DB transaction as state mutation.
8. For external side effect, persist intent/outbox first, execute outside transaction, then persist provider response and reconciliation status.

## Approval requirements
Human approval is mandatory for: SourcePolicy approval or rights escalation; external upload; binary persistence of external content; bulk export; Penpot apply; overwriting/removing existing Penpot nodes; promoting machine observations to verified facts; approving Design Direction; freezing Handoff baseline. Approval binds to exact content hash, actor, target and expiry. Any content mutation invalidates approval.

## Security controls
- Loopback API by default; short-lived capability token via controlled stdin/pipe handshake, never URL, argv, DB or logs.
- MCP stdio preferred; Streamable HTTP only with authentication and loopback binding by default.
- No arbitrary filesystem path from Agent. Asset access uses Engine-issued opaque refs.
- Allowlist local filesystem roots, canonicalize paths, reject symlink escape and archive traversal.
- Secrets only in OS credential vault; DB stores credential handles, never credential values.
- Audit payloads redact secrets and protected source content; logs use IDs and hashes.
