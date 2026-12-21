# V4 / V5.1 / V6 Reconciliation Audit

## Inputs inspected
- User-provided `design-intelligence-workbench-v4(1).zip` (90,296 bytes) extracted as 45 files.
- Prior generated `design-intelligence-workbench-v5.zip` (27,711 bytes).
- Prior `design-intelligence-workbench-v5.1-reconciled.zip` (122,479 bytes; 80 files in its root tree).
- Library source documents VISION, PRD, ARCHITECTURE, ENGINE-SPEC and TECH-STACK-DECISION were also inspected.

## V4 content preserved
The complete V4 tree is copied to `reference/v4/`, including 10 Skills, 11 JSON Schemas, two SQL migrations, examples and 17 documents. The previous V5.1 tree is preserved under `reference/v5.1/`.

## Six engineering gaps completed in this package
1. **Field-level domain reconciliation:** `docs/design-intelligence-workbench/domain/field-dictionary.md` and `docs/design-intelligence-workbench/reconciliation/v4-v6-field-map.md` map V4 tables/columns to canonical entities, migration treatment, rights conservatism and backfill.
2. **DTO/Schema/error contracts:** `docs/design-intelligence-workbench/contracts/protocol.md`, `rust-dto-map.md` and JSON Schema snapshots cover core DTO, errors, pagination, policy, assets, evidence, observations, knowledge entities, ChangeSet, Handoff and task records.
3. **Agent Kit:** all ten original V4 Skill files are retained and have a V6 capability/input/output/approval/failure appendix plus `skill.json` manifests and tool permission matrix.
4. **Phase tasks:** 39 task records across Phase 0–7, each with dependencies, allowed/forbidden paths, objective, independent acceptance, tests, blockers and rollback.
5. **DB/permission/idempotency:** additive migrations 003/004, single-writer/migration guidance, capability grants, source-rights inheritance and idempotency/external side-effect contract.
6. **Design IR:** recursive node and document schemas, token/component/page contracts, validation invariants, coordinate rules, merge semantics and Penpot mapping table.

## Important reconciliation decisions
- V4 architecture's three technical domains are retained, but one Workbench product and one Engine business core are authoritative.
- V4 `rights_declaration` is retained as legacy provenance; V6 per-operation permission flags default false. No inferred legal permission is granted from an `approved` status.
- V4 `derived_from_asset_id` is retained for compatibility while multi-parent edges become canonical.
- V4 Penpot file/page/node and session refs remain external references; local DB never becomes second design document store.
- Agent Host conversation remains external; only checkpoints and explicit decisions are stored.
- Old API tool names preserved where semantically valid; unsafe/raw tools explicitly prohibited.
- V4 SQL 001/002 remain immutable; 003/004 add rights, lineage, IR, grants, audit, idempotency and task DAG structures.
- V4 Skills are canonical workflow instructions; V6 appends contract manifests rather than replacing purpose/content.

## Known limits / not verified
- Rust source implementations and generated-from-Rust schema snapshots do not yet exist in this specification package.
- SQLite migrations were smoke-tested against an in-memory database seeded with representative V4 records using V4 001/002 then V6 003/004; migration against the user's populated live DB has not been run.
- Penpot API behavior, GPUI/GPUiKit, model accuracy and MCP host compatibility require actual environment validation in Phase 0.
- AgentKit manifests are normative specifications, not yet installed into a specific Agent Host.
