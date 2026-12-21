PRAGMA foreign_keys = ON;

-- Engine import and analysis lifecycle.
CREATE TABLE IF NOT EXISTS import_batches (
  id TEXT PRIMARY KEY,
  source_id TEXT REFERENCES sources(id) ON DELETE SET NULL,
  import_mode TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'queued',
  manifest_json TEXT NOT NULL DEFAULT '{}',
  rights_declaration TEXT NOT NULL,
  total_files INTEGER NOT NULL DEFAULT 0,
  processed_files INTEGER NOT NULL DEFAULT 0,
  error_json TEXT,
  created_at TEXT NOT NULL,
  finished_at TEXT
);

CREATE TABLE IF NOT EXISTS asset_derivatives (
  id TEXT PRIMARY KEY,
  source_asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  derivative_type TEXT NOT NULL,
  relative_path TEXT,
  sha256 TEXT,
  mime_type TEXT,
  policy_snapshot_id TEXT REFERENCES source_policies(id) ON DELETE SET NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL,
  UNIQUE(source_asset_id, derivative_type, sha256)
);

CREATE TABLE IF NOT EXISTS analysis_tasks (
  id TEXT PRIMARY KEY,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  screen_id TEXT REFERENCES screens(id) ON DELETE SET NULL,
  import_batch_id TEXT REFERENCES import_batches(id) ON DELETE SET NULL,
  task_type TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'queued',
  provider_mode TEXT NOT NULL DEFAULT 'agent_delegated',
  provider_name TEXT,
  model_name TEXT,
  model_version TEXT,
  prompt_version TEXT,
  input_json TEXT NOT NULL DEFAULT '{}',
  result_json TEXT,
  error_json TEXT,
  created_at TEXT NOT NULL,
  started_at TEXT,
  finished_at TEXT
);

CREATE TABLE IF NOT EXISTS extraction_observations (
  id TEXT PRIMARY KEY,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  analysis_task_id TEXT REFERENCES analysis_tasks(id) ON DELETE SET NULL,
  observation_type TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  confidence REAL NOT NULL DEFAULT 0.5,
  extraction_method TEXT NOT NULL,
  verification_status TEXT NOT NULL DEFAULT 'machine_extracted',
  policy_snapshot_id TEXT REFERENCES source_policies(id) ON DELETE SET NULL,
  created_at TEXT NOT NULL,
  verified_at TEXT
);

CREATE TABLE IF NOT EXISTS screen_regions (
  id TEXT PRIMARY KEY,
  screen_id TEXT NOT NULL REFERENCES screens(id) ON DELETE CASCADE,
  observation_id TEXT REFERENCES extraction_observations(id) ON DELETE SET NULL,
  parent_region_id TEXT REFERENCES screen_regions(id) ON DELETE CASCADE,
  region_type TEXT NOT NULL,
  semantic_role TEXT,
  bbox_json TEXT NOT NULL,
  text_content TEXT,
  confidence REAL NOT NULL DEFAULT 0.5,
  verification_status TEXT NOT NULL DEFAULT 'machine_extracted',
  attributes_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS motion_specs (
  id TEXT PRIMARY KEY,
  flow_id TEXT REFERENCES flows(id) ON DELETE SET NULL,
  from_screen_id TEXT REFERENCES screens(id) ON DELETE SET NULL,
  to_screen_id TEXT REFERENCES screens(id) ON DELETE SET NULL,
  trigger_type TEXT,
  motion_type TEXT NOT NULL,
  duration_ms INTEGER,
  easing TEXT,
  confidence REAL NOT NULL DEFAULT 0.5,
  estimation_status TEXT NOT NULL DEFAULT 'unknown',
  evidence_id TEXT REFERENCES evidence(id) ON DELETE SET NULL,
  details_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS embedding_records (
  id TEXT PRIMARY KEY,
  entity_type TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  modality TEXT NOT NULL,
  model_name TEXT NOT NULL,
  model_version TEXT NOT NULL,
  dimensions INTEGER NOT NULL,
  vector_ref TEXT NOT NULL,
  policy_snapshot_id TEXT REFERENCES source_policies(id) ON DELETE SET NULL,
  created_at TEXT NOT NULL,
  UNIQUE(entity_type, entity_id, modality, model_name, model_version)
);

-- Agent workflow checkpoints; do not store hidden reasoning or entire chat transcripts.
CREATE TABLE IF NOT EXISTS workflow_runs (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  workflow_type TEXT NOT NULL,
  current_stage TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'active',
  context_version INTEGER NOT NULL DEFAULT 1,
  checkpoint_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  finished_at TEXT
);

CREATE TABLE IF NOT EXISTS workflow_events (
  id TEXT PRIMARY KEY,
  workflow_run_id TEXT NOT NULL REFERENCES workflow_runs(id) ON DELETE CASCADE,
  sequence_no INTEGER NOT NULL,
  event_type TEXT NOT NULL,
  payload_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL,
  UNIQUE(workflow_run_id, sequence_no)
);

-- Penpot operation-level audit and recovery.
CREATE TABLE IF NOT EXISTS penpot_operation_logs (
  id TEXT PRIMARY KEY,
  change_set_id TEXT NOT NULL REFERENCES change_sets(id) ON DELETE CASCADE,
  operation_id TEXT NOT NULL,
  operation_index INTEGER NOT NULL,
  target_ref TEXT,
  status TEXT NOT NULL,
  request_hash TEXT NOT NULL,
  result_json TEXT,
  error_json TEXT,
  started_at TEXT,
  finished_at TEXT,
  UNIQUE(change_set_id, operation_id)
);

CREATE TABLE IF NOT EXISTS penpot_entity_mappings (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  engine_entity_type TEXT NOT NULL,
  engine_entity_id TEXT NOT NULL,
  penpot_link_id TEXT NOT NULL REFERENCES penpot_links(id) ON DELETE CASCADE,
  penpot_entity_type TEXT NOT NULL,
  penpot_entity_ref TEXT NOT NULL,
  mapping_status TEXT NOT NULL DEFAULT 'active',
  last_verified_at TEXT,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  UNIQUE(project_id, engine_entity_type, engine_entity_id, penpot_link_id, penpot_entity_ref)
);

CREATE INDEX IF NOT EXISTS idx_import_batches_status ON import_batches(status, created_at);
CREATE INDEX IF NOT EXISTS idx_analysis_tasks_status ON analysis_tasks(status, created_at);
CREATE INDEX IF NOT EXISTS idx_observations_asset ON extraction_observations(asset_id, observation_type);
CREATE INDEX IF NOT EXISTS idx_regions_screen ON screen_regions(screen_id, parent_region_id);
CREATE INDEX IF NOT EXISTS idx_workflow_project ON workflow_runs(project_id, status, updated_at);
CREATE INDEX IF NOT EXISTS idx_workflow_events_sequence ON workflow_events(workflow_run_id, sequence_no);
CREATE INDEX IF NOT EXISTS idx_penpot_ops_changeset ON penpot_operation_logs(change_set_id, operation_index);
CREATE INDEX IF NOT EXISTS idx_penpot_mapping_engine ON penpot_entity_mappings(engine_entity_type, engine_entity_id);
