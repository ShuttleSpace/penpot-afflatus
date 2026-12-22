CREATE TABLE extraction_provider_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    mode TEXT NOT NULL CHECK (mode IN ('disabled', 'local_command', 'cloud_api', 'agent_delegated')),
    local_command TEXT NOT NULL DEFAULT '',
    local_args_json TEXT NOT NULL DEFAULT '[]',
    cloud_endpoint TEXT NOT NULL DEFAULT '',
    cloud_model TEXT NOT NULL DEFAULT '',
    cloud_prompt_version TEXT NOT NULL DEFAULT 'extract-ui-v1',
    agent_instructions TEXT NOT NULL DEFAULT '',
    external_enabled INTEGER NOT NULL DEFAULT 0 CHECK (external_enabled IN (0, 1)),
    updated_at TEXT NOT NULL
);
