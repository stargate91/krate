CREATE TABLE IF NOT EXISTS undo_steps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL,
    kind TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS undo_items (
    step_id INTEGER NOT NULL REFERENCES undo_steps(id) ON DELETE CASCADE,
    ord INTEGER NOT NULL,
    path TEXT NOT NULL,
    new_path TEXT,
    before_tags_json TEXT,
    after_tags_json TEXT,
    before_cover_hashes_json TEXT,
    after_cover_hashes_json TEXT,
    after_mtime_ns INTEGER,
    PRIMARY KEY (step_id, ord)
);

CREATE INDEX IF NOT EXISTS idx_undo_items_step ON undo_items(step_id);

CREATE TABLE IF NOT EXISTS undo_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    cursor_step_id INTEGER NOT NULL DEFAULT 0
);

INSERT OR IGNORE INTO undo_state (id, cursor_step_id) VALUES (1, 0);

