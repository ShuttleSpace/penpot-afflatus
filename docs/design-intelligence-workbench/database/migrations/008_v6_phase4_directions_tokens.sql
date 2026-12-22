-- Phase 4 direction proposals and immutable token-set versions. Additive only.
CREATE TABLE IF NOT EXISTS direction_proposals (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  version INTEGER NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('proposed','approved','superseded')),
  proposal_json TEXT NOT NULL,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE(project_id, version)
);
CREATE INDEX IF NOT EXISTS idx_direction_proposals_project ON direction_proposals(project_id, version);

CREATE TABLE IF NOT EXISTS token_sets (
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  version INTEGER NOT NULL,
  approved INTEGER NOT NULL DEFAULT 0,
  token_set_json TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (project_id, version)
);
