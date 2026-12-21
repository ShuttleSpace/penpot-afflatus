# V6 Implementation Addendum

## Required implementation additions vs V5.1
- Canonical per-field DTO dictionary and migration map.
- Typed source-policy permission vector; no single `approved` flag is sufficient.
- Multi-parent lineage graph and revocation propagation.
- Idempotency records with request hash and scope; outbox/inbox dedupe.
- Human approval tied to exact Penpot ChangeSet content/base hashes.
- `unknown_outcome` recovery and `needs_reconciliation` state.
- Design IR recursive Node/Token/Component/Page schemas and validation.
- Agent Kit manifest and runtime capability/grant intersection.
- Every implementation task has its own specific acceptance criteria and rollback.

## Required source of truth implementation order
1. Domain model and ports.
2. DTOs + schema generator.
3. Storage repositories + migrations.
4. Authorization / SourcePolicy.
5. Jobs / idempotency / outbox.
6. Providers and analysis.
7. Design IR.
8. Penpot Gateway.
9. Handoff + MCP + CLI + Agent Kit.

The order is a dependency guideline; actual task DAG in `docs/design-intelligence-workbench/implementation/phase-*/` is the execution authority.

## Migration caveat
Migration 003 stores explicit permissions as false by default. A dedicated Rust backfill command must parse each V4 `policy_json` using `serde_json`, promote a field only when the legacy JSON contains an explicit boolean for that exact operation, and record counts and original policy version. `null`, absent, malformed or non-boolean values remain false. `requires_attribution` defaults true. Do not use status strings to infer rights. Review results before enabling persistent processing.
