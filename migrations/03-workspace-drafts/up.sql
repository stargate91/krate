CREATE TABLE IF NOT EXISTS workspace_session (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    paths_json TEXT NOT NULL,
    filter_query TEXT NOT NULL,
    sort_stack_json TEXT NOT NULL,
    manual_order_mode INTEGER NOT NULL,
    selected_paths_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS tag_drafts (
    path TEXT PRIMARY KEY,
    mtime_ns INTEGER NOT NULL,
    file_size INTEGER NOT NULL,
    draft_tags_json TEXT NOT NULL,
    draft_cover_hashes_json TEXT,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_tag_drafts_updated
    ON tag_drafts(updated_at);

