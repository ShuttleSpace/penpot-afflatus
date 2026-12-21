-- V6 migration 004: design IR versions, baselines, authorization, idempotency and durable task graph.
PRAGMA foreign_keys = ON;

ALTER TABLE change_sets ADD COLUMN base_snapshot_hash TEXT;
ALTER TABLE change_sets ADD COLUMN content_hash TEXT;
ALTER TABLE change_sets ADD COLUMN created_by TEXT;
ALTER TABLE change_sets ADD COLUMN approval_actor TEXT;
ALTER TABLE change_sets ADD COLUMN approval_content_hash TEXT;
ALTER TABLE change_sets ADD COLUMN version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE change_sets ADD COLUMN reconciliation_json TEXT;
ALTER TABLE penpot_operation_logs ADD COLUMN provider_operation_ref TEXT;
ALTER TABLE penpot_operation_logs ADD COLUMN outcome_state TEXT NOT NULL DEFAULT 'known';
ALTER TABLE jobs ADD COLUMN lease_owner TEXT;
ALTER TABLE jobs ADD COLUMN lease_expires_at TEXT;
ALTER TABLE jobs ADD COLUMN cancel_requested_at TEXT;
ALTER TABLE jobs ADD COLUMN last_error_code TEXT;

CREATE TABLE IF NOT EXISTS design_ir_documents (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  version INTEGER NOT NULL CHECK (version > 0),
  schema_version TEXT NOT NULL,
  content_hash TEXT NOT NULL CHECK (length(content_hash)=64),
  document_json TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('draft','validated','approved','superseded','rejected')),
  created_by TEXT NOT NULL,
  created_at TEXT NOT NULL,
  UNIQUE(project_id, version),
  UNIQUE(project_id, content_hash)
);
CREATE INDEX IF NOT EXISTS idx_design_ir_project_version ON design_ir_documents(project_id, version DESC);

CREATE TABLE IF NOT EXISTS design_baselines (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  design_ir_document_id TEXT NOT NULL REFERENCES design_ir_documents(id) ON DELETE RESTRICT,
  penpot_link_id TEXT REFERENCES penpot_links(id) ON DELETE SET NULL,
  penpot_snapshot_hash TEXT,
  handoff_version INTEGER,
  approved_by TEXT NOT NULL,
  approved_at TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('active','superseded','revoked')),
  created_at TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_one_active_design_baseline ON design_baselines(project_id) WHERE status='active';

CREATE TABLE IF NOT EXISTS capability_grants (
  id TEXT PRIMARY KEY,
  subject_type TEXT NOT NULL CHECK (subject_type IN ('human_user','agent_host','engine_service','system_job','source_adapter','penpot_gateway')),
  subject_id TEXT NOT NULL,
  capability TEXT NOT NULL,
  resource_scope TEXT NOT NULL,
  action TEXT NOT NULL,
  issued_by TEXT NOT NULL,
  issued_at TEXT NOT NULL,
  expires_at TEXT,
  revoked_at TEXT,
  reason TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS idx_capability_grants_subject ON capability_grants(subject_type, subject_id, capability, revoked_at, expires_at);
CREATE INDEX IF NOT EXISTS idx_capability_grants_resource ON capability_grants(resource_scope, action, revoked_at);

CREATE TABLE IF NOT EXISTS idempotency_records (
  id TEXT PRIMARY KEY,
  scope TEXT NOT NULL,
  idempotency_key TEXT NOT NULL,
  request_hash TEXT NOT NULL CHECK (length(request_hash)=64),
  contract_version TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('in_progress','succeeded','failed_retryable','failed_terminal','unknown_outcome')),
  result_ref TEXT,
  response_json TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  expires_at TEXT,
  UNIQUE(scope, idempotency_key)
);
CREATE INDEX IF NOT EXISTS idx_idempotency_expiry ON idempotency_records(expires_at);

CREATE TABLE IF NOT EXISTS audit_events (
  id TEXT PRIMARY KEY,
  actor_type TEXT NOT NULL,
  actor_id TEXT NOT NULL,
  action TEXT NOT NULL,
  resource_type TEXT NOT NULL,
  resource_id TEXT NOT NULL,
  outcome TEXT NOT NULL CHECK (outcome IN ('allowed','denied','succeeded','failed','requested')),
  reason_code TEXT,
  request_id TEXT,
  payload_redacted_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_audit_resource ON audit_events(resource_type, resource_id, created_at);
CREATE INDEX IF NOT EXISTS idx_audit_actor ON audit_events(actor_type, actor_id, created_at);

CREATE TABLE IF NOT EXISTS outbox_events (
  id TEXT PRIMARY KEY,
  aggregate_type TEXT NOT NULL,
  aggregate_id TEXT NOT NULL,
  event_type TEXT NOT NULL,
  dedupe_key TEXT NOT NULL UNIQUE,
  payload_json TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','leased','delivered','dead_letter')),
  attempts INTEGER NOT NULL DEFAULT 0,
  available_at TEXT NOT NULL,
  lease_owner TEXT,
  lease_expires_at TEXT,
  last_error_code TEXT,
  created_at TEXT NOT NULL,
  delivered_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_outbox_delivery ON outbox_events(status, available_at);

CREATE TABLE IF NOT EXISTS workflow_tasks (
  id TEXT PRIMARY KEY,
  workflow_run_id TEXT NOT NULL REFERENCES workflow_runs(id) ON DELETE CASCADE,
  task_key TEXT NOT NULL,
  task_type TEXT NOT NULL,
  state TEXT NOT NULL CHECK (state IN ('pending','ready','running','waiting_approval','succeeded','failed','blocked','cancelled')),
  idempotency_key TEXT NOT NULL,
  input_json TEXT NOT NULL DEFAULT '{}',
  output_ref TEXT,
  attempts INTEGER NOT NULL DEFAULT 0,
  max_attempts INTEGER NOT NULL DEFAULT 3,
  available_at TEXT NOT NULL,
  lease_owner TEXT,
  lease_expires_at TEXT,
  error_json TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE(workflow_run_id, task_key),
  UNIQUE(workflow_run_id, idempotency_key)
);
CREATE INDEX IF NOT EXISTS idx_workflow_tasks_ready ON workflow_tasks(state, available_at);
CREATE TABLE IF NOT EXISTS workflow_task_edges (
  workflow_run_id TEXT NOT NULL REFERENCES workflow_runs(id) ON DELETE CASCADE,
  predecessor_task_id TEXT NOT NULL REFERENCES workflow_tasks(id) ON DELETE CASCADE,
  successor_task_id TEXT NOT NULL REFERENCES workflow_tasks(id) ON DELETE CASCADE,
  PRIMARY KEY(predecessor_task_id, successor_task_id),
  CHECK(predecessor_task_id <> successor_task_id)
);
CREATE INDEX IF NOT EXISTS idx_task_edges_successor ON workflow_task_edges(successor_task_id);
