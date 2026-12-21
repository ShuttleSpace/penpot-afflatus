PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS projects (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'draft',
  platforms_json TEXT NOT NULL DEFAULT '[]',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  archived_at TEXT,
  deleted_at TEXT
);

CREATE TABLE IF NOT EXISTS design_briefs (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL UNIQUE REFERENCES projects(id) ON DELETE CASCADE,
  brief_json TEXT NOT NULL,
  version INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sources (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  source_type TEXT NOT NULL,
  base_url TEXT,
  access_mode TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 0,
  policy_status TEXT NOT NULL DEFAULT 'unknown',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS source_policies (
  id TEXT PRIMARY KEY,
  source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  version TEXT NOT NULL,
  policy_json TEXT NOT NULL,
  evidence_url TEXT,
  reviewed_at TEXT,
  reviewed_by TEXT,
  expires_at TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS apps (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  publisher TEXT,
  category TEXT,
  platforms_json TEXT NOT NULL DEFAULT '[]',
  source_id TEXT REFERENCES sources(id) ON DELETE SET NULL,
  source_url TEXT,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS source_items (
  id TEXT PRIMARY KEY,
  source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  external_id TEXT,
  item_type TEXT NOT NULL,
  title TEXT,
  source_url TEXT NOT NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  policy_snapshot_id TEXT REFERENCES source_policies(id) ON DELETE SET NULL,
  captured_at TEXT NOT NULL,
  expires_at TEXT,
  UNIQUE(source_id, external_id)
);

CREATE TABLE IF NOT EXISTS assets (
  id TEXT PRIMARY KEY,
  sha256 TEXT NOT NULL UNIQUE,
  relative_path TEXT NOT NULL,
  mime_type TEXT NOT NULL,
  size_bytes INTEGER NOT NULL,
  width INTEGER,
  height INTEGER,
  duration_ms INTEGER,
  rights_declaration TEXT NOT NULL,
  policy_status TEXT NOT NULL DEFAULT 'pending_review',
  source_id TEXT REFERENCES sources(id) ON DELETE SET NULL,
  source_url TEXT,
  derived_from_asset_id TEXT REFERENCES assets(id) ON DELETE SET NULL,
  metadata_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL,
  deleted_at TEXT
);

CREATE TABLE IF NOT EXISTS screens (
  id TEXT PRIMARY KEY,
  app_id TEXT REFERENCES apps(id) ON DELETE SET NULL,
  source_item_id TEXT REFERENCES source_items(id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  platform TEXT NOT NULL,
  screen_type TEXT NOT NULL,
  state TEXT,
  description TEXT,
  layout_summary TEXT,
  sections_json TEXT NOT NULL DEFAULT '[]',
  design_tokens_json TEXT NOT NULL DEFAULT '{}',
  evidence_status TEXT NOT NULL DEFAULT 'unverified',
  confidence REAL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS screen_assets (
  screen_id TEXT NOT NULL REFERENCES screens(id) ON DELETE CASCADE,
  asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
  role TEXT NOT NULL DEFAULT 'reference',
  sort_order INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(screen_id, asset_id, role)
);

CREATE TABLE IF NOT EXISTS flows (
  id TEXT PRIMARY KEY,
  app_id TEXT REFERENCES apps(id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  user_goal TEXT,
  platform TEXT,
  trigger TEXT,
  completion_condition TEXT,
  evidence_status TEXT NOT NULL DEFAULT 'unverified',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS flow_screens (
  flow_id TEXT NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
  screen_id TEXT NOT NULL REFERENCES screens(id) ON DELETE CASCADE,
  step_order INTEGER NOT NULL,
  user_action TEXT NOT NULL,
  system_response TEXT,
  state_transition TEXT,
  PRIMARY KEY(flow_id, step_order)
);

CREATE TABLE IF NOT EXISTS component_patterns (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  category TEXT NOT NULL,
  problem TEXT NOT NULL,
  structure_json TEXT NOT NULL DEFAULT '[]',
  variants_json TEXT NOT NULL DEFAULT '[]',
  interaction_notes_json TEXT NOT NULL DEFAULT '[]',
  platform_notes_json TEXT NOT NULL DEFAULT '{}',
  when_to_use_json TEXT NOT NULL DEFAULT '[]',
  when_not_to_use_json TEXT NOT NULL DEFAULT '[]',
  tradeoffs_json TEXT NOT NULL DEFAULT '[]',
  confidence REAL,
  status TEXT NOT NULL DEFAULT 'draft',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS style_profiles (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  platform TEXT NOT NULL,
  tone_keywords_json TEXT NOT NULL DEFAULT '[]',
  visual_attributes_json TEXT NOT NULL DEFAULT '{}',
  do_rules_json TEXT NOT NULL DEFAULT '[]',
  avoid_rules_json TEXT NOT NULL DEFAULT '[]',
  is_primary_direction INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS evidence (
  id TEXT PRIMARY KEY,
  claim TEXT NOT NULL,
  source_type TEXT NOT NULL,
  source_ref TEXT NOT NULL,
  source_url TEXT,
  captured_at TEXT NOT NULL,
  verification_status TEXT NOT NULL DEFAULT 'unverified',
  confidence REAL NOT NULL DEFAULT 0.5,
  policy_snapshot_id TEXT REFERENCES source_policies(id) ON DELETE SET NULL,
  locator_json TEXT,
  notes TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS research_runs (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  query_plan_json TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'queued',
  report_markdown TEXT,
  started_at TEXT,
  finished_at TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS research_results (
  id TEXT PRIMARY KEY,
  research_run_id TEXT NOT NULL REFERENCES research_runs(id) ON DELETE CASCADE,
  item_type TEXT NOT NULL,
  item_id TEXT NOT NULL,
  score REAL,
  score_breakdown_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS design_decisions (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  decision TEXT NOT NULL,
  rationale TEXT NOT NULL,
  alternatives_json TEXT NOT NULL DEFAULT '[]',
  confidence REAL,
  status TEXT NOT NULL DEFAULT 'proposed',
  version INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS decision_evidence (
  decision_id TEXT NOT NULL REFERENCES design_decisions(id) ON DELETE CASCADE,
  evidence_id TEXT NOT NULL REFERENCES evidence(id) ON DELETE CASCADE,
  PRIMARY KEY(decision_id, evidence_id)
);

CREATE TABLE IF NOT EXISTS review_issues (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  original_feedback TEXT NOT NULL,
  agent_interpretation TEXT,
  acceptance_criteria_json TEXT NOT NULL DEFAULT '[]',
  status TEXT NOT NULL DEFAULT 'open',
  penpot_page_ref TEXT,
  penpot_node_ref TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS review_events (
  id TEXT PRIMARY KEY,
  review_issue_id TEXT NOT NULL REFERENCES review_issues(id) ON DELETE CASCADE,
  event_type TEXT NOT NULL,
  payload_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS penpot_links (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  file_url TEXT,
  file_ref TEXT,
  session_ref_redacted TEXT,
  connection_status TEXT NOT NULL DEFAULT 'unknown',
  capabilities_json TEXT NOT NULL DEFAULT '{}',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS change_sets (
  id TEXT PRIMARY KEY,
  penpot_link_id TEXT NOT NULL REFERENCES penpot_links(id) ON DELETE CASCADE,
  status TEXT NOT NULL DEFAULT 'proposed',
  operations_json TEXT NOT NULL,
  impact_summary TEXT NOT NULL,
  approval_token_hash TEXT,
  approved_at TEXT,
  applied_at TEXT,
  verified_at TEXT,
  result_json TEXT,
  error_json TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS handoffs (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  version INTEGER NOT NULL,
  relative_path TEXT NOT NULL,
  manifest_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  UNIQUE(project_id, version)
);

CREATE TABLE IF NOT EXISTS jobs (
  id TEXT PRIMARY KEY,
  type TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'queued',
  attempts INTEGER NOT NULL DEFAULT 0,
  idempotency_key TEXT UNIQUE,
  available_at TEXT NOT NULL,
  started_at TEXT,
  finished_at TEXT,
  error_json TEXT,
  created_at TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS library_fts USING fts5(
  entity_type UNINDEXED,
  entity_id UNINDEXED,
  title,
  body,
  tags,
  tokenize = 'unicode61'
);

CREATE INDEX IF NOT EXISTS idx_screens_app_type ON screens(app_id, screen_type);
CREATE INDEX IF NOT EXISTS idx_assets_policy ON assets(policy_status, created_at);
CREATE INDEX IF NOT EXISTS idx_source_items_source ON source_items(source_id, item_type);
CREATE INDEX IF NOT EXISTS idx_jobs_status_available ON jobs(status, available_at);
CREATE INDEX IF NOT EXISTS idx_review_project_status ON review_issues(project_id, status);
CREATE INDEX IF NOT EXISTS idx_evidence_status ON evidence(verification_status, captured_at);
