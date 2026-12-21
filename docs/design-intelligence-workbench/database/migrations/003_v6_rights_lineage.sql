-- V6 migration 003: explicit rights permissions and multi-parent asset lineage.
-- 001/002 are historical V4 migrations and must remain immutable.
PRAGMA foreign_keys = ON;

ALTER TABLE source_policies ADD COLUMN can_display INTEGER NOT NULL DEFAULT 0 CHECK (can_display IN (0,1));
ALTER TABLE source_policies ADD COLUMN can_analyze_transiently INTEGER NOT NULL DEFAULT 0 CHECK (can_analyze_transiently IN (0,1));
ALTER TABLE source_policies ADD COLUMN can_store_metadata INTEGER NOT NULL DEFAULT 0 CHECK (can_store_metadata IN (0,1));
ALTER TABLE source_policies ADD COLUMN can_persist_binary INTEGER NOT NULL DEFAULT 0 CHECK (can_persist_binary IN (0,1));
ALTER TABLE source_policies ADD COLUMN can_cache INTEGER NOT NULL DEFAULT 0 CHECK (can_cache IN (0,1));
ALTER TABLE source_policies ADD COLUMN can_index_text INTEGER NOT NULL DEFAULT 0 CHECK (can_index_text IN (0,1));
ALTER TABLE source_policies ADD COLUMN can_store_derived_summary INTEGER NOT NULL DEFAULT 0 CHECK (can_store_derived_summary IN (0,1));
ALTER TABLE source_policies ADD COLUMN can_embed INTEGER NOT NULL DEFAULT 0 CHECK (can_embed IN (0,1));
ALTER TABLE source_policies ADD COLUMN can_export INTEGER NOT NULL DEFAULT 0 CHECK (can_export IN (0,1));
ALTER TABLE source_policies ADD COLUMN requires_attribution INTEGER NOT NULL DEFAULT 1 CHECK (requires_attribution IN (0,1));
ALTER TABLE source_policies ADD COLUMN retention_ttl_seconds INTEGER NOT NULL DEFAULT 0 CHECK (retention_ttl_seconds >= 0);
ALTER TABLE source_policies ADD COLUMN policy_status TEXT NOT NULL DEFAULT 'pending_review';

ALTER TABLE assets ADD COLUMN origin_kind TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE assets ADD COLUMN rights_state TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE assets ADD COLUMN policy_snapshot_id TEXT REFERENCES source_policies(id) ON DELETE RESTRICT;
ALTER TABLE assets ADD COLUMN retention_until TEXT;
ALTER TABLE assets ADD COLUMN legacy_rights_declaration TEXT;
ALTER TABLE assets ADD COLUMN policy_invalidated_at TEXT;

ALTER TABLE source_items ADD COLUMN rights_state TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE source_items ADD COLUMN retention_until TEXT;
ALTER TABLE source_items ADD COLUMN policy_invalidated_at TEXT;

ALTER TABLE asset_derivatives ADD COLUMN rights_state TEXT NOT NULL DEFAULT 'unknown';
ALTER TABLE asset_derivatives ADD COLUMN retention_until TEXT;
ALTER TABLE extraction_observations ADD COLUMN policy_invalidated_at TEXT;
ALTER TABLE evidence ADD COLUMN policy_invalidated_at TEXT;
ALTER TABLE embedding_records ADD COLUMN policy_invalidated_at TEXT;

CREATE TABLE IF NOT EXISTS asset_lineage_edges (
  parent_asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  child_asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  relation TEXT NOT NULL CHECK (relation IN ('derived_from','crop_of','transcode_of','thumbnail_of','aggregate_of','extracted_from')),
  policy_snapshot_id TEXT REFERENCES source_policies(id) ON DELETE RESTRICT,
  created_at TEXT NOT NULL,
  PRIMARY KEY(parent_asset_id, child_asset_id, relation),
  CHECK(parent_asset_id <> child_asset_id)
);
CREATE TABLE IF NOT EXISTS derived_data_lineage (
  id TEXT PRIMARY KEY,
  parent_asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  child_kind TEXT NOT NULL CHECK (child_kind IN ('asset_derivative','observation','screen_region','embedding','evidence','summary','fts_document','cache_entry','export_artifact')),
  child_id TEXT NOT NULL,
  relation TEXT NOT NULL CHECK (relation IN ('derived_from','extracted_from','indexed_from','embedded_from','summarized_from','cached_from','exported_from')),
  policy_snapshot_id TEXT REFERENCES source_policies(id) ON DELETE RESTRICT,
  created_at TEXT NOT NULL,
  UNIQUE(parent_asset_id, child_kind, child_id, relation)
);
CREATE INDEX IF NOT EXISTS idx_derived_lineage_child ON derived_data_lineage(child_kind, child_id);
CREATE INDEX IF NOT EXISTS idx_derived_lineage_parent ON derived_data_lineage(parent_asset_id);

CREATE INDEX IF NOT EXISTS idx_asset_lineage_child ON asset_lineage_edges(child_asset_id);
CREATE INDEX IF NOT EXISTS idx_asset_lineage_parent ON asset_lineage_edges(parent_asset_id);
CREATE INDEX IF NOT EXISTS idx_asset_rights_expiry ON assets(rights_state, retention_until);
CREATE INDEX IF NOT EXISTS idx_source_policy_status_expiry ON source_policies(policy_status, expires_at);
CREATE INDEX IF NOT EXISTS idx_policy_invalidated_asset ON assets(policy_invalidated_at);

-- Conservative V4 compatibility copy; this does not infer permission from legacy approval labels.
UPDATE assets SET legacy_rights_declaration = rights_declaration WHERE legacy_rights_declaration IS NULL;
INSERT OR IGNORE INTO asset_lineage_edges(parent_asset_id, child_asset_id, relation, policy_snapshot_id, created_at)
SELECT derived_from_asset_id, id, 'derived_from', NULL, created_at
FROM assets WHERE derived_from_asset_id IS NOT NULL AND derived_from_asset_id <> id;
INSERT OR IGNORE INTO derived_data_lineage(id, parent_asset_id, child_kind, child_id, relation, policy_snapshot_id, created_at)
SELECT 'legacy-derivative-' || id, source_asset_id, 'asset_derivative', id, 'derived_from', policy_snapshot_id, created_at
FROM asset_derivatives;
INSERT OR IGNORE INTO derived_data_lineage(id, parent_asset_id, child_kind, child_id, relation, policy_snapshot_id, created_at)
SELECT 'legacy-observation-' || id, asset_id, 'observation', id, 'extracted_from', policy_snapshot_id, created_at
FROM extraction_observations;
INSERT OR IGNORE INTO derived_data_lineage(id, parent_asset_id, child_kind, child_id, relation, policy_snapshot_id, created_at)
SELECT 'legacy-region-' || r.id, o.asset_id, 'screen_region', r.id, 'extracted_from', o.policy_snapshot_id, r.created_at
FROM screen_regions r JOIN extraction_observations o ON o.id = r.observation_id;
INSERT OR IGNORE INTO derived_data_lineage(id, parent_asset_id, child_kind, child_id, relation, policy_snapshot_id, created_at)
SELECT 'legacy-embedding-' || e.id, a.id, 'embedding', e.id, 'embedded_from', e.policy_snapshot_id, e.created_at
FROM embedding_records e JOIN assets a ON e.entity_type = 'asset' AND e.entity_id = a.id;
INSERT OR IGNORE INTO derived_data_lineage(id, parent_asset_id, child_kind, child_id, relation, policy_snapshot_id, created_at)
SELECT 'legacy-evidence-' || e.id, a.id, 'evidence', e.id, 'derived_from', e.policy_snapshot_id, e.created_at
FROM evidence e JOIN assets a ON e.source_type = 'asset' AND e.source_ref = a.id;
-- Derivative rows are not Asset rows; Application lineage resolver traverses asset_derivatives separately.
