# System Architecture — normative

## Product topology
```text
GPUI Desktop ─┐
CLI ──────────┼── Application Facade ── Domain Ports
REST/Axum ───┤             │
MCP/rmcp ────┘             ├── SQLite (single writer) + Asset Store
                           ├── Durable Jobs / Outbox
                           ├── Source / Vision / Embedding Providers
                           └── Penpot Gateway Adapter ── official Penpot MCP / optional companion plugin

External Agent Host ── Engine MCP (di_*) / Penpot Gateway tools (dp_*)
```

## Workspace source placement
- The canonical Git/Cargo workspace root is `penpot-afflatus/`. Keep root governance, implementation plans, schemas, migrations and orchestration scripts at this level.
- Product source lives directly at the `penpot-afflatus/` workspace root. `workspace-layout.json` sets `project_root` to the workspace-relative path `.`.
- Task `allowed_paths` use `{{PROJECT_ROOT}}/...`; under the canonical setting these resolve to root-relative `apps/`, `crates/`, `tests/`, `benches/` and `packaging/` paths.

## Runtime modes
- Embedded mode: Desktop owns one Engine instance in-process; same Application Facade.
- Service mode: headless Engine daemon exposes loopback Axum/SSE and `rmcp`; desktop/CLI/MCP clients connect to it.
- Single-writer rule applies to the data directory in both modes. Use OS advisory lock; lock metadata must include process ID and startup nonce. Stale lock recovery verifies process liveness before removal.
- Do not run a second writer even if SQLite WAL is enabled. WAL improves reader/writer concurrency but does not replace the process-level single-writer policy.

## Crate boundaries (initial grouping, not a requirement for empty crates)
| Crate/module | Owns | Must not depend on |
|---|---|---|
| `domain` | entities, value objects, lifecycle policies, domain errors | DB/GUI/network/SDK |
| `application` | use cases, authorization orchestration, ports, transaction boundaries | concrete adapter implementations |
| `contracts` | REST/MCP DTOs, serde/schemars, versioned enums | GUI and DB |
| `storage` | SQLx repositories, migrations, FTS, idempotency/audit persistence | UI |
| `asset-store` | content hashes, safe paths, derivatives, lifecycle cleanup | model APIs |
| `ingestion` / `sources` | manifest validation, source adapters, rights-aware capture | unrestricted crawler |
| `media` / `vision` / `embedding` | media processing and replaceable providers | domain private provider types |
| `retrieval` / `intelligence` | FTS/vector retrieval, evidence synthesis | Penpot SDK |
| `jobs` | durable job state, retries, DAG scheduler, outbox | UI thread |
| `penpot` | capability snapshot, mapping, typed ChangeSet, verification | raw arbitrary execute-code API exposed to Agent |
| `handoff` | immutable handoff artifact generation | code repository mutation |
| `api` / `mcp` / `cli` | transport adapters | duplicated business rules |
| `desktop` | views, state presentation, user interaction | direct DB access |

## Application service rules
- Every state-changing use case declares actor, resource, action, idempotency, and audit behavior.
- Authorization occurs inside Application, not only in UI/MCP middleware.
- Use-case transaction commits entity changes + audit event + outbox event atomically.
- Outbox consumers are at-least-once; each consumer must deduplicate by event ID.
- External side effect never occurs inside a database transaction; write a durable intent first, call provider, then persist result/reconciliation.

## Technical selection gates
- Rust core, Tokio, Axum, rmcp, SQLx, SQLite/FTS5, serde/schemars are accepted architecture choices, but exact crate versions/MSRV are locked only after build validation.
- GPUI + `iamnbutler/gpuikit` must pass `docs/design-intelligence-workbench/implementation/phase-0/P0-01` and visual/accessibility prototype gate.
- Penpot support is capability-discovered at runtime; the Gateway publishes only tested supported operations.
- Vision/OCR/embedding providers are pluggable; no model runtime is a required dependency for core import/search/project functions.
