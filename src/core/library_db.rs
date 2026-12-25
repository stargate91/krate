use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, OptionalExtension, params};

use crate::core::model::{AudioProperties, CoverArt, CoverEdit, CoverKind, TagData, Track};

#[derive(Debug, Clone, Default)]
pub struct LibraryStats {
    pub file_count: usize,
    pub cover_count: usize,
    pub db_size_bytes: u64,
}

type CachedFileRow = (
    i64,
    i64,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
);

pub struct LibraryDb {
    conn: Connection,
}

impl LibraryDb {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent()
            && !parent.as_os_str().is_empty()
            && !parent.exists()
        {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create library DB dir: {e}"))?;
        }

        let conn = Connection::open(db_path)
            .map_err(|e| format!("Failed to open library DB ({}): {e}", db_path.display()))?;
        const SCHEMA_VERSION: i64 = 2;
        let current_ver: i64 = conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .map_err(|e| format!("Failed to read library DB schema version: {e}"))?;
        if current_ver != 0 && current_ver < SCHEMA_VERSION {
            tracing::info!(old_version = current_ver, new_version = SCHEMA_VERSION, "Rebuilding library DB cache for updated schema");
            conn.execute_batch("DROP TABLE IF EXISTS files; DROP TABLE IF EXISTS covers;")
                .map_err(|e| format!("Failed to reset outdated library DB tables: {e}"))?;
        }
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA user_version = 2;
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
             );",
        )
        .map_err(|e| format!("Failed to initialize library DB schema: {e}"))?;

        Ok(Self { conn })
    }

    pub fn normalize_include_dirs(include_dirs: &[PathBuf]) -> Vec<String> {
        include_dirs
            .iter()
            .map(|dir| {
                let norm = normalize_path_key(dir);
                format!("{norm}/")
            })
            .collect()
    }

    pub fn should_cache_path_normalized(path: &Path, normalized_prefixes: &[String]) -> bool {
        if normalized_prefixes.is_empty() {
            return true;
        }
        let norm_path = normalize_path_key(path);
        normalized_prefixes.iter().any(|prefix| {
            let dir_no_slash = &prefix[..prefix.len().saturating_sub(1)];
            norm_path == dir_no_slash || norm_path.starts_with(prefix)
        })
    }

    pub fn should_cache_path(path: &Path, include_dirs: &[PathBuf]) -> bool {
        if include_dirs.is_empty() {
            return true;
        }
        let norm_path = normalize_path_key(path);
        include_dirs.iter().any(|dir| {
            let norm_dir = normalize_path_key(dir);
            norm_path == norm_dir || norm_path.starts_with(&format!("{norm_dir}/"))
        })
    }

    pub fn file_mtime_and_size(path: &Path) -> Result<(i64, u64), String> {
        let meta = fs::metadata(path)
            .map_err(|e| format!("Failed to stat file ({}): {e}", path.display()))?;
        let size = meta.len();
        let mtime = meta
            .modified()
            .map_err(|e| format!("Failed to read mtime ({}): {e}", path.display()))?;
        let dur = mtime
            .duration_since(UNIX_EPOCH)
            .map_err(|e| format!("Pre-epoch mtime ({}): {e}", path.display()))?;
        let ns = dur.as_nanos().min(i64::MAX as u128) as i64;
        Ok((ns, size))
    }

    pub fn get_if_fresh(&self, path: &Path, id: u64) -> Option<Track> {
        let (mtime_ns, file_size) = match Self::file_mtime_and_size(path) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(error = %e, "Skipping library DB cache lookup due to file stat failure");
                return None;
            }
        };
        let key = normalize_path_key(path);

        let mut stmt = match self.conn.prepare_cached(
            "SELECT mtime_ns, file_size, tag_data_json, properties_json, tag_summary, tag_read, cover_hashes_json, file_mod_date, file_create_date
             FROM files WHERE path = ?1",
        ) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "Library DB get_if_fresh prepare failed");
                return None;
            }
        };

        let row: Option<CachedFileRow> = match stmt
                .query_row(params![key], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                    ))
                })
                .optional()
            {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "Library DB get_if_fresh query failed");
                    return None;
                }
            };

        let (
            db_mtime,
            db_size,
            tag_json,
            props_json,
            tag_summary,
            tag_read,
            cover_hashes_json,
            file_mod_date,
            file_create_date,
        ) = row?;

        if db_mtime != mtime_ns || db_size as u64 != file_size {
            return None;
        }

        let tags: TagData = match serde_json::from_str(&tag_json) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Corrupt cached TagData JSON in library DB");
                return None;
            }
        };
        let properties: AudioProperties = match serde_json::from_str(&props_json) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Corrupt cached AudioProperties JSON in library DB");
                return None;
            }
        };
        let cover_hashes: Vec<String> = match serde_json::from_str(&cover_hashes_json) {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Corrupt cached cover hashes JSON in library DB");
                return None;
            }
        };
        let cover_count = cover_hashes.len();
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();

        Some(Track {
            id,
            path: path.to_path_buf(),
            file_name,
            original_tags: tags.clone(),
            current_tags: tags,
            original_has_cover: cover_count > 0,
            original_cover_count: cover_count,
            cover_edit: CoverEdit::Unchanged { cover_count },
            properties,
            tag_summary,
            tag_read,
            file_size_bytes: file_size,
            file_mod_date,
            file_create_date,
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        })
    }

    pub fn get_covers(&self, path: &Path) -> Option<Vec<CoverArt>> {
        let key = normalize_path_key(path);
        let mut f_stmt = match self
            .conn
            .prepare_cached("SELECT cover_hashes_json FROM files WHERE path = ?1")
        {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "Library DB get_covers prepare failed");
                return None;
            }
        };
        let hashes_json: String = match f_stmt
            .query_row(params![key], |r| r.get(0))
            .optional()
        {
            Ok(Some(v)) => v,
            Ok(None) => return None,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Library DB get_covers query failed");
                return None;
            }
        };
        let hashes: Vec<String> = match serde_json::from_str(&hashes_json) {
            Ok(h) => h,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Corrupt cached cover hashes JSON");
                return None;
            }
        };
        let mut c_stmt = match self
            .conn
            .prepare_cached("SELECT pic_type, mime_type, description, data FROM covers WHERE hash = ?1")
        {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "Library DB get_covers cover prepare failed");
                return None;
            }
        };
        let mut covers = Vec::with_capacity(hashes.len());
        for h in hashes {
            let row: Option<(String, String, String, Vec<u8>)> = match c_stmt
                .query_row(params![h], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .optional()
            {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "Library DB cover lookup failed");
                    return None;
                }
            };
            let Some((kind_str, mime, desc, data)) = row else {
                tracing::warn!(path = %path.display(), "Missing referenced cover blob in library DB cache; falling back to disk");
                return None;
            };
            let pic_type = CoverKind::from_label(&kind_str);
            covers.push(CoverArt::from_bytes_full(pic_type, mime, desc, data));
        }
        Some(covers)
    }

    pub fn upsert_track(&self, track: &Track, covers: Option<&[CoverArt]>) -> Result<(), String> {
        let (mtime_ns, file_size) = Self::file_mtime_and_size(&track.path)?;
        let key = normalize_path_key(&track.path);

        let cover_hashes: Vec<String> = if let Some(list) = covers {
            let mut hashes = Vec::with_capacity(list.len());
            for art in list {
                let h = hash_cover(art);
                self.conn
                    .execute(
                        "INSERT OR IGNORE INTO covers (hash, pic_type, mime_type, description, data)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![
                            h,
                            art.pic_type.label(),
                            art.mime_type,
                            art.description,
                            art.data.as_slice()
                        ],
                    )
                    .map_err(|e| format!("Failed to cache cover: {e}"))?;
                hashes.push(h);
            }
            hashes
        } else {
            // Preserve existing hashes if count matches, or empty
            let existing: Option<String> = self
                .conn
                .query_row(
                    "SELECT cover_hashes_json FROM files WHERE path = ?1",
                    params![key],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| format!("Failed querying existing cover hashes: {e}"))?;
            match existing {
                Some(j) => {
                    let parsed: Vec<String> = serde_json::from_str(&j)
                        .map_err(|e| format!("Corrupt existing cover_hashes_json: {e}"))?;
                    if parsed.len() == track.original_cover_count {
                        parsed
                    } else {
                        Vec::new()
                    }
                }
                None => Vec::new(),
            }
        };

        let tag_json = serde_json::to_string(&track.current_tags)
            .map_err(|e| format!("Serialize TagData failed: {e}"))?;
        let props_json = serde_json::to_string(&track.properties)
            .map_err(|e| format!("Serialize AudioProperties failed: {e}"))?;
        let hashes_json = serde_json::to_string(&cover_hashes)
            .map_err(|e| format!("Serialize cover hashes failed: {e}"))?;

        self.conn
            .execute(
                "INSERT INTO files (
                     path, mtime_ns, file_size, tag_data_json, properties_json,
                     tag_summary, tag_read, cover_hashes_json, file_mod_date, file_create_date
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(path) DO UPDATE SET
                     mtime_ns = excluded.mtime_ns,
                     file_size = excluded.file_size,
                     tag_data_json = excluded.tag_data_json,
                     properties_json = excluded.properties_json,
                     tag_summary = excluded.tag_summary,
                     tag_read = excluded.tag_read,
                     cover_hashes_json = excluded.cover_hashes_json,
                     file_mod_date = excluded.file_mod_date,
                     file_create_date = excluded.file_create_date",
                params![
                    key,
                    mtime_ns,
                    file_size as i64,
                    tag_json,
                    props_json,
                    track.tag_summary,
                    track.tag_read,
                    hashes_json,
                    track.file_mod_date,
                    track.file_create_date
                ],
            )
            .map_err(|e| format!("Failed to upsert library track: {e}"))?;

        Ok(())
    }

    pub fn upsert_batch(&mut self, items: &[(&Track, Option<&[CoverArt]>)]) -> Result<(), String> {
        if items.is_empty() {
            return Ok(());
        }
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Begin library transaction failed: {e}"))?;
        {
            let mut existing_cov_stmt = tx
                .prepare_cached("SELECT cover_hashes_json FROM files WHERE path = ?1")
                .map_err(|e| format!("Prepare existing cover lookup failed: {e}"))?;
            let mut cov_stmt = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO covers (hash, pic_type, mime_type, description, data)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| format!("Prepare cover insert failed: {e}"))?;
            let mut file_stmt = tx
                .prepare_cached(
                    "INSERT INTO files (
                         path, mtime_ns, file_size, tag_data_json, properties_json,
                         tag_summary, tag_read, cover_hashes_json, file_mod_date, file_create_date
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                     ON CONFLICT(path) DO UPDATE SET
                         mtime_ns = excluded.mtime_ns,
                         file_size = excluded.file_size,
                         tag_data_json = excluded.tag_data_json,
                         properties_json = excluded.properties_json,
                         tag_summary = excluded.tag_summary,
                         tag_read = excluded.tag_read,
                         cover_hashes_json = excluded.cover_hashes_json,
                         file_mod_date = excluded.file_mod_date,
                         file_create_date = excluded.file_create_date",
                )
                .map_err(|e| format!("Prepare file upsert failed: {e}"))?;

            for (track, covers) in items {
                let (mtime_ns, file_size) = Self::file_mtime_and_size(&track.path)?;
                let key = normalize_path_key(&track.path);
                let cover_hashes: Vec<String> = if let Some(list) = covers {
                    let mut hashes = Vec::with_capacity(list.len());
                    for art in *list {
                        let h = hash_cover(art);
                        cov_stmt
                            .execute(params![
                                h,
                                art.pic_type.label(),
                                art.mime_type,
                                art.description,
                                art.data.as_slice()
                            ])
                            .map_err(|e| format!("Failed to cache cover in batch: {e}"))?;
                        hashes.push(h);
                    }
                    hashes
                } else {
                    let existing: Option<String> = existing_cov_stmt
                        .query_row(params![key], |r| r.get(0))
                        .optional()
                        .map_err(|e| format!("Failed querying existing cover hashes in batch: {e}"))?;
                    match existing {
                        Some(j) => {
                            let parsed: Vec<String> = serde_json::from_str(&j)
                                .map_err(|e| format!("Corrupt existing cover_hashes_json in batch: {e}"))?;
                            if parsed.len() == track.original_cover_count {
                                parsed
                            } else {
                                Vec::new()
                            }
                        }
                        None => Vec::new(),
                    }
                };

                let tag_json = serde_json::to_string(&track.current_tags)
                    .map_err(|e| format!("Serialize TagData failed: {e}"))?;
                let props_json = serde_json::to_string(&track.properties)
                    .map_err(|e| format!("Serialize AudioProperties failed: {e}"))?;
                let hashes_json = serde_json::to_string(&cover_hashes)
                    .map_err(|e| format!("Serialize cover hashes failed: {e}"))?;

                file_stmt
                    .execute(params![
                        key,
                        mtime_ns,
                        file_size as i64,
                        tag_json,
                        props_json,
                        track.tag_summary,
                        track.tag_read,
                        hashes_json,
                        track.file_mod_date,
                        track.file_create_date
                    ])
                    .map_err(|e| format!("Failed to upsert library track: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Commit library transaction failed: {e}"))
    }

    pub fn remove_path(&self, path: &Path) -> Result<(), String> {
        let key = normalize_path_key(path);
        self.conn
            .execute("DELETE FROM files WHERE path = ?1", params![key])
            .map_err(|e| {
                tracing::warn!(path = %path.display(), error = %e, "Failed to remove path from library DB");
                format!("Failed to remove path from library DB: {e}")
            })?;
        Ok(())
    }

    pub fn remove_paths_batch(&self, paths: &[PathBuf]) -> Result<(), String> {
        if paths.is_empty() {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction().map_err(|e| {
            tracing::warn!(error = %e, "Failed opening transaction for batch delete in library DB");
            format!("Failed opening batch delete transaction: {e}")
        })?;
        {
            let mut stmt = tx
                .prepare_cached("DELETE FROM files WHERE path = ?1")
                .map_err(|e| {
                    tracing::warn!(error = %e, "Failed preparing batch delete in library DB");
                    format!("Failed preparing batch delete: {e}")
                })?;
            for p in paths {
                let key = normalize_path_key(p);
                stmt.execute(params![key]).map_err(|e| {
                    tracing::warn!(path = %p.display(), error = %e, "Failed deleting path from library DB");
                    format!("Failed deleting path from library DB: {e}")
                })?;
            }
        }
        tx.commit().map_err(|e| {
            tracing::warn!(error = %e, "Failed committing batch delete in library DB");
            format!("Failed committing batch delete: {e}")
        })
    }

    pub fn rename_path(&self, old_path: &Path, new_path: &Path) -> Result<(), String> {
        let old_key = normalize_path_key(old_path);
        let new_key = normalize_path_key(new_path);
        self.conn
            .execute(
                "UPDATE OR REPLACE files SET path = ?2 WHERE path = ?1",
                params![old_key, new_key],
            )
            .map_err(|e| {
                tracing::warn!(old = %old_path.display(), new = %new_path.display(), error = %e, "Failed renaming path in library DB");
                format!("Failed renaming path in library DB: {e}")
            })?;
        Ok(())
    }

    pub fn rename_paths_batch(&self, moves: &[(PathBuf, PathBuf)]) -> Result<(), String> {
        if moves.is_empty() {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction().map_err(|e| {
            tracing::warn!(error = %e, "Failed opening transaction for batch rename in library DB");
            format!("Failed opening batch rename transaction: {e}")
        })?;
        {
            let mut stmt = tx
                .prepare_cached("UPDATE OR REPLACE files SET path = ?2 WHERE path = ?1")
                .map_err(|e| {
                    tracing::warn!(error = %e, "Failed preparing batch rename in library DB");
                    format!("Failed preparing batch rename: {e}")
                })?;
            for (old_p, new_p) in moves {
                let old_key = normalize_path_key(old_p);
                let new_key = normalize_path_key(new_p);
                stmt.execute(params![old_key, new_key]).map_err(|e| {
                    tracing::warn!(old = %old_p.display(), new = %new_p.display(), error = %e, "Failed renaming path in library DB batch");
                    format!("Failed renaming path in library DB batch: {e}")
                })?;
            }
        }
        tx.commit().map_err(|e| {
            tracing::warn!(error = %e, "Failed committing batch rename in library DB");
            format!("Failed committing batch rename: {e}")
        })
    }

    pub fn cleanup_missing(&self) -> Result<(usize, usize), String> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, cover_hashes_json FROM files")
            .map_err(|e| format!("Query library files failed: {e}"))?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| format!("Iterate library files failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read library file row failed: {e}"))?;
        drop(stmt);

        let mut missing_paths = Vec::new();
        let mut referenced_hashes: HashSet<String> = HashSet::new();
        for (p, hashes_json) in rows {
            if Path::new(&p).exists() {
                let hashes = serde_json::from_str::<Vec<String>>(&hashes_json).map_err(|e| {
                    format!("Corrupt cover hash list for '{p}' in library DB: {e}")
                })?;
                referenced_hashes.extend(hashes);
            } else {
                missing_paths.push(p);
            }
        }

        let removed_files = missing_paths.len();

        let mut cov_stmt = self
            .conn
            .prepare("SELECT hash FROM covers")
            .map_err(|e| format!("Query library covers failed: {e}"))?;
        let all_hashes: Vec<String> = cov_stmt
            .query_map([], |r| r.get(0))
            .map_err(|e| format!("Iterate library covers failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read library cover row failed: {e}"))?;
        drop(cov_stmt);

        let orphaned_hashes: Vec<String> = all_hashes
            .into_iter()
            .filter(|h| !referenced_hashes.contains(h))
            .collect();
        let removed_covers = orphaned_hashes.len();

        if removed_files > 0 || removed_covers > 0 {
            let tx = self
                .conn
                .unchecked_transaction()
                .map_err(|e| format!("Begin cleanup transaction failed: {e}"))?;
            if removed_files > 0 {
                let mut del_file = tx
                    .prepare_cached("DELETE FROM files WHERE path = ?1")
                    .map_err(|e| format!("Prepare file delete failed: {e}"))?;
                for p in missing_paths {
                    del_file
                        .execute(params![p])
                        .map_err(|e| format!("Delete missing file entry failed: {e}"))?;
                }
            }
            if removed_covers > 0 {
                let mut del_cov = tx
                    .prepare_cached("DELETE FROM covers WHERE hash = ?1")
                    .map_err(|e| format!("Prepare cover delete failed: {e}"))?;
                for h in orphaned_hashes {
                    del_cov
                        .execute(params![h])
                        .map_err(|e| format!("Delete orphaned cover failed: {e}"))?;
                }
            }
            tx.commit()
                .map_err(|e| format!("Commit cleanup transaction failed: {e}"))?;
        }

        Ok((removed_files, removed_covers))
    }

    pub fn clear(&self) -> Result<(), String> {
        self.conn
            .execute_batch("DELETE FROM files; DELETE FROM covers; VACUUM;")
            .map_err(|e| format!("Failed to clear library DB: {e}"))
    }

    pub fn stats(&self, db_path: &Path) -> LibraryStats {
        let file_count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "Failed querying library file count");
                0
            });
        let cover_count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM covers", [], |r| r.get(0))
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "Failed querying library cover count");
                0
            });
        let db_size_bytes = fs::metadata(db_path)
            .map(|m| m.len())
            .unwrap_or_else(|e| {
                tracing::warn!(path = %db_path.display(), error = %e, "Failed querying library DB file size");
                0
            });
        LibraryStats {
            file_count: file_count.max(0) as usize,
            cover_count: cover_count.max(0) as usize,
            db_size_bytes,
        }
    }
}

fn normalize_path_key(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    let trimmed = s.trim_end_matches('/');
    #[cfg(windows)]
    {
        trimmed.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        trimmed.to_string()
    }
}

fn hash_cover(art: &CoverArt) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x9e37_79b9_7f4a_7c15;
    let feed = |b: &[u8], s1: &mut u64, s2: &mut u64| {
        for &byte in b {
            *s1 ^= byte as u64;
            *s1 = s1.wrapping_mul(0x0100_0000_01b3);
            *s2 = s2.rotate_left(7).wrapping_add(byte as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        }
    };
    feed(art.pic_type.label().as_bytes(), &mut h1, &mut h2);
    feed(b"|", &mut h1, &mut h2);
    feed(art.mime_type.as_bytes(), &mut h1, &mut h2);
    feed(b"|", &mut h1, &mut h2);
    feed(art.description.as_bytes(), &mut h1, &mut h2);
    feed(b"|", &mut h1, &mut h2);
    feed(&art.data, &mut h1, &mut h2);
    format!("{h1:016x}{h2:016x}")
}

