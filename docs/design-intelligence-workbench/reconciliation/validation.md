# V6 Package Validation Report

Generated: 2026-12-20 (Asia/Tokyo)

## Source preservation
- Original V4 archive extracted file count: 45
- V4 SHA-256 manifest entries: 44; mismatches: 0
- V4 copy-to-package content hash mismatches: 0
- Prior V5.1 tree preserved: 80 files

## V6 specification inventory
- JSON files: 125
- JSON Schema snapshots: 41 (contract + Design IR)
- V6 Design IR example fixtures: 1
- V6 protocol example fixtures: 2
- Preserved V4 Bundle examples: 2
- Agent Skills with V6 manifests: 10
- Independent task records: 39 across Phase 0–7
- Additive migrations: 003 and 004; V4 migrations 001/002 retained byte-for-byte
- Payload files excluding `PACKAGE-MANIFEST.json` and `SHA256SUMS`: 334

## Executed validation commands
Command: `./scripts/run-validation.sh`

```text
JSON files: 125; schema snapshots: 43; V4 bundle fixtures: 2; V6 contract examples: 3; skill manifests: 10; task descriptors: 39
PASS: JSON syntax, Schema meta-validation, refs, example, Skills and task DAG
PASS 001_initial.sql
PASS 002_engine_penpot_agent_extensions.sql
PASS 003_v6_rights_lineage.sql
PASS 004_v6_ir_auth_idempotency.sql
PASS: seeded V4 records migrate through 003/004; asset/derivative/observation/region/embedding/evidence lineage preserved; permissions default-deny; FK check clean
```

Result: **PASS** for JSON parsing, Draft 2020-12 schema meta-validation, Design IR / Error / ChangeSet examples, 10 Skill manifests, 39 task descriptors, task dependency existence and acyclicity, V4 bundle fixtures, and SQLite migration smoke testing.

The SQLite test applies V4 001/002 then V6 003/004 to an in-memory DB seeded with V4 source/policy/project/asset/derivative/observation/region/embedding/evidence records. It verifies lineage backfill, conservative permission defaults and `PRAGMA foreign_key_check`.

## Not run / explicitly unverified
- Rust compilation: **NOT RUN** — this is a specification and contract package, not the application workspace implementation.
- GPUI / GPUiKit runtime and performance: **NOT RUN** — Phase 0 P0-01/P0-02.
- Live Penpot integration and visual read-back: **NOT RUN** — Phase 0 P0-03/P0-04.
- Real model quality evaluation: **NOT RUN** — Phase 0 P0-06.
- Live MCP host compatibility: **NOT RUN** — Phase 0 P0-08.
- Upgrade of a populated user database: **NOT RUN** — requires isolated backup/copy and operator approval. The smoke test is not a production migration sign-off.

No integration that was not executed is marked passed.
