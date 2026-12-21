-- Phase 3 analysis tasks, observations, regions, human verification, evidence-aware retrieval,
-- resumable research runs and reference locks. Additive only; 006 data remains valid.

-- The v1 engine migration already defined a legacy analysis_tasks table with a
-- different shape. Preserve its rows under a legacy name and create the v6 table.
ALTER TABLE analysis_tasks RENAME TO legacy_analysis_tasks;
DROP INDEX IF EXISTS idx_analysis_tasks_status;

CREATE TABLE IF NOT EXISTS analysis_tasks (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  entity_id TEXT NOT NULL,
  entity_kind TEXT NOT NULL,
  asset_id TEXT,
  capability TEXT NOT NULL,
  status TEXT NOT NULL,
  attempts INTEGER NOT NULL DEFAULT 0,
  max_attempts INTEGER NOT NULL,
  idempotency_key TEXT NOT NULL UNIQUE,
  input_ref TEXT NOT NULL,
  source_ref TEXT NOT NULL,
  policy_snapshot_id TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  error TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_analysis_tasks_project ON analysis_tasks(project_id, created_at);
CREATE INDEX IF NOT EXISTS idx_analysis_tasks_status ON analysis_tasks(status, updated_at);

CREATE TABLE IF NOT EXISTS observations (
  id TEXT PRIMARY KEY,
  entity_id TEXT NOT NULL,
  entity_kind TEXT NOT NULL,
  provider TEXT NOT NULL,
  model TEXT NOT NULL,
  source_ref TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  confidence REAL NOT NULL,
  status TEXT NOT NULL DEFAULT 'extracted',
  version INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_observations_entity ON observations(entity_id, status);

CREATE TABLE IF NOT EXISTS observation_regions (
  id TEXT PRIMARY KEY,
  observation_id TEXT NOT NULL REFERENCES observations(id) ON DELETE CASCADE,
  parent_id TEXT REFERENCES observation_regions(id) ON DELETE CASCADE,
  bbox_x REAL NOT NULL,
  bbox_y REAL NOT NULL,
  bbox_width REAL NOT NULL,
  bbox_height REAL NOT NULL,
  coordinate_space TEXT NOT NULL,
  image_width INTEGER NOT NULL,
  image_height INTEGER NOT NULL,
  label TEXT NOT NULL,
  confidence REAL NOT NULL,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_observation_regions_obs ON observation_regions(observation_id);

CREATE TABLE IF NOT EXISTS verification_events (
  id TEXT PRIMARY KEY,
  observation_id TEXT NOT NULL REFERENCES observations(id) ON DELETE CASCADE,
  action TEXT NOT NULL,
  actor_type TEXT NOT NULL,
  actor_id TEXT NOT NULL,
  note TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_verification_events_obs ON verification_events(observation_id, created_at);

CREATE TABLE IF NOT EXISTS observation_facts (
  id TEXT PRIMARY KEY,
  observation_id TEXT NOT NULL REFERENCES observations(id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  value_json TEXT NOT NULL,
  confidence REAL NOT NULL,
  verified_event_id TEXT NOT NULL REFERENCES verification_events(id) ON DELETE CASCADE,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_observation_facts_obs ON observation_facts(observation_id);

CREATE TABLE IF NOT EXISTS retrieval_documents (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  source_id TEXT NOT NULL,
  policy_snapshot_id TEXT NOT NULL,
  title TEXT NOT NULL,
  body TEXT NOT NULL,
  tags_json TEXT NOT NULL DEFAULT '[]',
  provenance_json TEXT NOT NULL DEFAULT '{}',
  evidence_json TEXT NOT NULL DEFAULT '[]',
  rights_state TEXT NOT NULL,
  can_index_text INTEGER NOT NULL DEFAULT 0,
  can_embed INTEGER NOT NULL DEFAULT 0,
  confidence REAL NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE(entity_type, entity_id)
);

CREATE VIRTUAL TABLE IF NOT EXISTS retrieval_fts USING fts5(
  document_id UNINDEXED,
  title,
  body,
  tags,
  tokenize='unicode61'
);

CREATE TABLE IF NOT EXISTS retrieval_embeddings (
  id TEXT PRIMARY KEY,
  document_id TEXT NOT NULL REFERENCES retrieval_documents(id) ON DELETE CASCADE,
  model TEXT NOT NULL,
  vector_json TEXT NOT NULL,
  dim INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  UNIQUE(document_id, model)
);
CREATE INDEX IF NOT EXISTS idx_retrieval_embeddings_doc ON retrieval_embeddings(document_id);

-- Extend existing research_results table with board fields used by Phase 3.
ALTER TABLE research_results ADD COLUMN title TEXT;
ALTER TABLE research_results ADD COLUMN evidence_ids_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE research_results ADD COLUMN confidence REAL;
ALTER TABLE research_results ADD COLUMN payload_json TEXT NOT NULL DEFAULT '{}';

CREATE TABLE IF NOT EXISTS reference_locks (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  purpose TEXT NOT NULL,
  evidence_ids_json TEXT NOT NULL,
  policy_snapshot_id TEXT NOT NULL,
  locked_by TEXT NOT NULL,
  locked_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_reference_locks_project ON reference_locks(project_id, locked_at);
