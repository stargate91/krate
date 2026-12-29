CREATE TABLE IF NOT EXISTS app_config (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS action_groups (
    ord INTEGER NOT NULL,
    name TEXT PRIMARY KEY,
    payload_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS column_defs (
    ord INTEGER NOT NULL,
    id TEXT PRIMARY KEY,
    payload_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tag_panel_fields (
    ord INTEGER PRIMARY KEY,
    payload_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS field_mappings (
    ord INTEGER PRIMARY KEY,
    payload_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS external_tools (
    ord INTEGER PRIMARY KEY,
    payload_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS history_entries (
    kind TEXT NOT NULL,
    value TEXT NOT NULL,
    use_count INTEGER NOT NULL DEFAULT 1,
    last_used_at INTEGER NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (kind, value)
);

CREATE INDEX IF NOT EXISTS idx_history_kind_last_used
    ON history_entries(kind, pinned DESC, last_used_at DESC);

