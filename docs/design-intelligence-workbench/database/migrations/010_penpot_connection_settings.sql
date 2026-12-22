CREATE TABLE penpot_connection_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    session_id TEXT NOT NULL,
    base_url TEXT NOT NULL,
    file_ref TEXT NOT NULL,
    project_ref TEXT NOT NULL,
    bridge_argv_json TEXT NOT NULL,
    page_name TEXT,
    timeout_ms INTEGER NOT NULL DEFAULT 30000 CHECK (timeout_ms > 0),
    updated_at TEXT NOT NULL
);
