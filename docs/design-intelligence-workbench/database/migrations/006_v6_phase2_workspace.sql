-- Phase 2 workspace, curated references and rebuildable library projection.
ALTER TABLE projects ADD COLUMN version INTEGER NOT NULL DEFAULT 1;

CREATE TABLE IF NOT EXISTS reference_records (
  entity_id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('app','screen','flow','pattern','style','asset')),
  machine_observation_json TEXT NOT NULL DEFAULT '{}',
  confidence REAL NOT NULL DEFAULT 0.5,
  verification_status TEXT NOT NULL DEFAULT 'machine_extracted'
    CHECK (verification_status IN ('machine_extracted','unverified','verified','rejected')),
  confirmed_title TEXT,
  confirmed_tags_json TEXT NOT NULL DEFAULT '[]',
  confirmed_fields_json TEXT NOT NULL DEFAULT '{}',
  confirmed_by TEXT,
  confirmed_at TEXT,
  version INTEGER NOT NULL DEFAULT 1,
  updated_by TEXT NOT NULL DEFAULT 'system',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  deleted_at TEXT
);

CREATE TABLE IF NOT EXISTS reference_record_versions (
  entity_id TEXT NOT NULL REFERENCES reference_records(entity_id) ON DELETE CASCADE,
  version INTEGER NOT NULL,
  snapshot_json TEXT NOT NULL,
  actor_type TEXT NOT NULL,
  actor_id TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (entity_id, version)
);

CREATE TABLE IF NOT EXISTS reference_relationships (
  id TEXT PRIMARY KEY,
  source_entity_id TEXT NOT NULL REFERENCES reference_records(entity_id) ON DELETE RESTRICT,
  target_entity_id TEXT NOT NULL REFERENCES reference_records(entity_id) ON DELETE RESTRICT,
  relation_type TEXT NOT NULL,
  created_by TEXT NOT NULL,
  version INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  deleted_at TEXT,
  deleted_by TEXT
);

CREATE TABLE IF NOT EXISTS reference_evidence_links (
  entity_id TEXT NOT NULL REFERENCES reference_records(entity_id) ON DELETE RESTRICT,
  evidence_id TEXT NOT NULL REFERENCES evidence(id) ON DELETE RESTRICT,
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  PRIMARY KEY (entity_id, evidence_id)
);

CREATE TABLE IF NOT EXISTS library_documents (
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  title TEXT NOT NULL,
  body TEXT NOT NULL,
  tags_json TEXT NOT NULL DEFAULT '[]',
  provenance_json TEXT NOT NULL DEFAULT '{}',
  rights_state TEXT NOT NULL,
  can_index_text INTEGER NOT NULL DEFAULT 0,
  confidence REAL NOT NULL DEFAULT 0.5,
  policy_snapshot_id TEXT REFERENCES source_policies(id) ON DELETE SET NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (entity_type, entity_id)
);

CREATE INDEX IF NOT EXISTS idx_reference_records_kind ON reference_records(kind, verification_status);
CREATE INDEX IF NOT EXISTS idx_reference_relationships_source ON reference_relationships(source_entity_id, deleted_at);
CREATE INDEX IF NOT EXISTS idx_library_documents_rights ON library_documents(rights_state, entity_type);
