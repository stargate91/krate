CREATE TABLE IF NOT EXISTS covers (
    hash TEXT PRIMARY KEY,
    pic_type TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    description TEXT NOT NULL,
    data BLOB NOT NULL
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
    file_create_date TEXT NOT NULL
);

