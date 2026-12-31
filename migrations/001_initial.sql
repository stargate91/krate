CREATE TABLE IF NOT EXISTS covers (
    hash TEXT PRIMARY KEY,
    pic_type TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    description TEXT NOT NULL,
    data BLOB NOT NULL,
    thumb_w INTEGER,
    thumb_h INTEGER,
    thumb_rgba BLOB
);

CREATE TABLE IF NOT EXISTS files (
    path TEXT PRIMARY KEY,
    mtime_ns INTEGER NOT NULL,
    file_size INTEGER NOT NULL,
    tag_data_json TEXT NOT NULL,
    properties_json TEXT NOT NULL,
    tag_summary TEXT NOT NULL,
    tag_read TEXT NOT NULL,
    cover_hashes_json TEXT NOT NULL,
    file_mod_date TEXT NOT NULL,
    file_create_date TEXT NOT NULL,
    dir_path TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL DEFAULT '',
    artist TEXT NOT NULL DEFAULT '',
    album TEXT NOT NULL DEFAULT '',
    album_artist TEXT NOT NULL DEFAULT '',
    genre TEXT NOT NULL DEFAULT '',
    year TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_files_dir_path ON files(dir_path);
CREATE INDEX IF NOT EXISTS idx_files_artist ON files(artist COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS idx_files_album ON files(album COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS idx_files_album_artist ON files(album_artist COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS idx_files_genre ON files(genre COLLATE NOCASE);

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

CREATE TABLE IF NOT EXISTS ui_prefs (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
