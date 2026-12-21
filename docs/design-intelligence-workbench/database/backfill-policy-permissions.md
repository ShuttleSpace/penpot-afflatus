# Backfill Procedure for V4 SourcePolicy JSON

This is an Engine command contract, not a SQL-only migration. Implement `diw migrate backfill-policy-permissions --dry-run` and `--apply`.

For each `source_policies` row:
1. Parse `policy_json` as JSON object. Invalid/non-object records remain all-deny and are reported.
2. For each operation key (`can_display`, `can_analyze_transiently`, `can_store_metadata`, `can_persist_binary`, `can_cache`, `can_index_text`, `can_store_derived_summary`, `can_embed`, `can_export`), copy only a literal JSON boolean; otherwise write `0`.
3. `requires_attribution`: copy literal bool; otherwise `1`.
4. `retention_ttl_seconds`: accept integer 0..31,536,000; otherwise `0`.
5. Never infer permissions from `sources.enabled`, `policy_status`, `reviewed_at`, `rights_declaration` or free-text evidence URL.
6. Emit report: rows scanned, explicit true/false by operation, invalid policy rows, rows requiring human review, policy versions.
7. `--apply` requires backup hash and explicit human confirmation; update in a transaction and append audit event.
8. Backfill `derived_data_lineage` from existing `asset_derivatives` and `extraction_observations`; resolve `screen_regions` through their observation. Check that every protected derived record can trace to one or more ancestor assets.
9. After apply, policy status remains `pending_review` until reviewer confirms mapping against actual source permission evidence.

The command must be idempotent: rerunning against the same policy row and same source JSON yields no additional permission changes.
