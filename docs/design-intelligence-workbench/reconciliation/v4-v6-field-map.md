# V4 → V6 Field-Level Reconciliation

## Rules
1. V4 migrations `001_initial.sql` and `002_engine_penpot_agent_extensions.sql` are immutable history.
2. Do not drop or reinterpret populated data in place. V6 adds columns/tables and dual-reads legacy fields during migration.
3. Any rights migration is conservative: lack of explicit operation permission maps to `false`, not inferred `true`.
4. IDs and historical timestamps must remain stable. Never rewrite source references to make records appear first-party.

## Entity/table map
| V4 table / field | V6 canonical entity / field | Migration treatment |
|---|---|---|
| `projects.id/name/status/platforms_json/created_at/updated_at` | `Project` | Keep; normalize platforms JSON; add optimistic version through additive migration only if required |
| `design_briefs.brief_json/version` | `DesignBrief.content/version` | Validate JSON against versioned DesignBrief schema; invalid legacy JSON quarantined, not discarded |
| `sources.source_type/base_url/access_mode/enabled/policy_status` | `Source` | Keep identity; normalize enum; `enabled=1` alone never grants permissions |
| `source_policies.version/policy_json/evidence_url/reviewed_at/reviewed_by/expires_at` | `SourcePolicy` | Preserve immutable snapshots; parse permissions; absent/unknown permissions => false |
| `source_items.external_id/item_type/source_url/metadata_json/policy_snapshot_id/captured_at/expires_at` | `SourceItem` | Keep refs and capture times; policy snapshot remains immutable |
| `assets.sha256/relative_path/mime_type/size_bytes/width/height/duration_ms` | `Asset` | Keep; validate path and recompute hash before migration is considered complete |
| `assets.rights_declaration` | `Asset.origin_kind + rights_state` | Preserve original text in `legacy_rights_declaration`; classify only from explicit human-confirmed evidence |
| `assets.policy_status/source_id/source_url/policy_snapshot_id` | `Asset.rights_state/source_ref/policy_snapshot_id` | Existing policy status maps to review status only; permission set is re-evaluated |
| `assets.derived_from_asset_id` | `AssetLineageEdge(parent,child,derived_from)` | Backfill one edge; preserve legacy column until verified |
| `asset_derivatives.source_asset_id/derivative_type/policy_snapshot_id` | `AssetDerivative + AssetLineageEdge` | Insert lineage edge; do not assume derivative permission broader than parent |
| `apps` | `App` | Retain metadata; source-derived fields must carry source policy context |
| `screens.state/layout_summary/sections_json/design_tokens_json/evidence_status/confidence` | `Screen` | Preserve; classify machine-extracted parts into Observation, only human-reviewed fields remain confirmed Screen facts |
| `screen_assets` | `Screen.asset_refs` join | Keep association; resolve rights for each use |
| `flows` / `flow_screens` | `Flow` / `FlowStep` | Preserve order; use unique `(flow_id, step_order)` |
| `component_patterns` | `ComponentPattern` | `status=draft` remains draft; no automatic verified promotion |
| `style_profiles` | `StyleProfile` | Preserve platform and visual rules; validate JSON shape |
| `evidence` | `Evidence` | Preserve immutable claim/source/capture/policy fields; confidence range check |
| `extraction_observations` | `ExtractionObservation` | Keep append-only; verification must not mutate payload |
| `screen_regions` | `ScreenRegion` | Preserve bounding boxes with explicit coordinate-space version; parent cycles prohibited |
| `motion_specs` | `MotionSpec` | Mark inferred duration/easing as estimated unless backed by direct capture evidence |
| `embedding_records` | `EmbeddingRecord` | Rebuild only when `can_embed=true` under current+captured policy; else delete/disable |
| `research_runs/results` | `ResearchRun/ResearchResult` | Keep job/result provenance; filter no-longer-eligible sources on retrieval |
| `design_decisions/decision_evidence` | `DesignDecision` | Preserve; approved state requires reviewer audit and evidence/exception reason |
| `workflow_runs/events` | `WorkflowRun/Event` | Keep explicit checkpoint/event only; remove any hidden reasoning accidentally present |
| `penpot_links` | `PenpotLink` | Keep refs and capability snapshot; scrub credentials from URL/metadata/session fields |
| `penpot_entity_mappings` | `PenpotEntityMapping` | Keep mapping; revalidate external refs before write |
| `change_sets/penpot_operation_logs` | `ChangeSet/OperationLog` | Preserve operation identity and result; reconcile in-flight legacy rows before retry |
| `review_issues/events` | `ReviewIssue/ReviewEvent` | Keep feedback and state events; anchor refs remain external refs |
| `handoffs` | `Handoff` | Keep immutable prior path/manifest; schema-validate before export |
| `jobs` | `Job` | Keep status/attempts; `idempotency_key` scoped by operation in V6 |
| `library_fts` | Search projection | Rebuild from currently permitted entities only; never treat as source of truth |

## Additive V6 columns and tables
- Migration 003: explicit per-operation SourcePolicy permissions, rights snapshots and multi-parent lineage edges.
- Migration 004: design IR versions/baselines, capability grants, idempotency records, audit/outbox and typed durable workflow task graph.

## Backfill procedure
1. Stop Engine and acquire exclusive data-directory lock.
2. Create verified backup and record DB `user_version`, hash, file size.
3. Apply 003/004 inside transactional migration runner (one migration per transaction).
4. Parse each legacy policy JSON; fill explicit operation flags only from explicit values. Missing/null/invalid => `0`.
5. Map `assets.rights_declaration` into `legacy_rights_declaration`; do not infer license class from free text automatically.
6. Populate `asset_lineage_edges` from `derived_from_asset_id`; populate `derived_data_lineage` from `asset_derivatives` and `extraction_observations`; resolve screen regions through their observation; detect cycles and duplicate edges.
7. Scan Penpot URLs/session metadata for credential-like material; quarantine rows until manually confirmed safe.
8. Rebuild FTS/Embedding projections from currently eligible data only.
9. Produce migration report with counts: scanned, updated, quarantined, skipped, policy-denied, checksum failures.
10. Reopen Engine; verify FK integrity, hashes, counts and rollback plan before write access.

## Rollback
SQLite DDL/data changes are backed up before migration. A logical downgrade is not guaranteed for added tables/columns. Rollback means stop service and restore the verified pre-migration backup; never delete new columns manually on a live DB.
