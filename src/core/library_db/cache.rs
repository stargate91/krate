use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, params};

use crate::core::model::{
    AudioProperties, CoverArt, CoverEdit, CoverKind, DecodedThumb, TagData, Track,
    cover_content_key, decode_cover_thumbnail,
};

use super::{
    COVER_THUMB_DIM, LibraryDb, hash_cover, insert_cover_with_thumb, normalize_dir_key,
    normalize_path_key,
};

pub type CachedFileRow = (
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

impl LibraryDb {
    /// Loads all cached file rows belonging to `dir` in a single SQL query.
    pub fn load_dir_cache(&self, dir: &Path) -> HashMap<String, CachedFileRow> {
        let dir_key = normalize_path_key(dir);
        let mut out = HashMap::new();
        let mut stmt = match self.conn.prepare_cached(
            "SELECT path, mtime_ns, file_size, tag_data_json, properties_json, tag_summary, tag_read, cover_hashes_json, file_mod_date, file_create_date
             FROM files WHERE dir_path = ?1",
        ) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "Library DB load_dir_cache prepare failed");
                return out;
            }
        };
        let rows = match stmt.query_map(params![dir_key], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                ),
            ))
        }) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(dir = %dir.display(), error = %e, "Library DB load_dir_cache query failed");
                return out;
            }
        };
        for item in rows {
            match item {
                Ok((p, row)) => {
                    out.insert(p, row);
                }
                Err(e) => {
                    tracing::warn!(dir = %dir.display(), error = %e, "Failed reading cached directory row");
                }
            }
        }
        out
    }

    pub fn track_from_cached_row(
        row: &CachedFileRow,
        path: &Path,
        mtime_ns: i64,
        file_size: u64,
        id: u64,
    ) -> Option<Track> {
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
        ) = row;

        if *db_mtime != mtime_ns || *db_size as u64 != file_size {
            return None;
        }

        let tags: TagData = match serde_json::from_str(tag_json) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Corrupt cached TagData JSON in library DB");
                return None;
            }
        };
        let properties: AudioProperties = match serde_json::from_str(props_json) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Corrupt cached AudioProperties JSON in library DB");
                return None;
            }
        };
        let cover_hashes: Vec<String> = match serde_json::from_str(cover_hashes_json) {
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
            tag_summary: tag_summary.clone(),
            tag_read: tag_read.clone(),
            file_size_bytes: file_size,
            file_mod_date: file_mod_date.clone(),
            file_create_date: file_create_date.clone(),
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        })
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

        row.as_ref()
            .and_then(|r| Self::track_from_cached_row(r, path, mtime_ns, file_size, id))
    }

    pub fn get_covers(&self, path: &Path) -> Option<Vec<CoverArt>> {
        self.get_covers_with_thumb(path).map(|(list, _)| list)
    }

    pub fn get_covers_with_thumb(
        &self,
        path: &Path,
    ) -> Option<(Vec<CoverArt>, Option<DecodedThumb>)> {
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
        self.load_covers_by_hashes(&hashes)
    }

    pub(crate) fn load_covers_by_hashes(
        &self,
        hashes: &[String],
    ) -> Option<(Vec<CoverArt>, Option<DecodedThumb>)> {
        type CoverRow = (String, String, String, Vec<u8>, Option<i64>, Option<i64>, Option<Vec<u8>>);
        let mut c_stmt = match self.conn.prepare_cached(
            "SELECT pic_type, mime_type, description, data, thumb_w, thumb_h, thumb_rgba
             FROM covers WHERE hash = ?1",
        ) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "Library DB get_covers cover prepare failed");
                return None;
            }
        };
        let mut covers = Vec::with_capacity(hashes.len());
        let mut first_thumb: Option<DecodedThumb> = None;

        for (idx, h) in hashes.iter().enumerate() {
            let row: Option<CoverRow> = match c_stmt
                .query_row(params![h], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                })
                .optional()
            {
                Ok(r) => r,
                Err(e) => {
                    tracing::warn!(hash = %h, error = %e, "Library DB cover lookup failed");
                    return None;
                }
            };
            let Some((kind_str, mime, desc, data, tw, th, trgba)) = row else {
                tracing::warn!(hash = %h, "Missing referenced cover blob in library DB cache; falling back to disk");
                return None;
            };
            if idx == 0 {
                if let (Some(w), Some(h_px), Some(rgba)) = (tw, th, trgba)
                    && w > 0
                    && h_px > 0
                {
                    first_thumb = Some(DecodedThumb {
                        key: cover_content_key(&data),
                        width: w as u32,
                        height: h_px as u32,
                        rgba,
                    });
                } else if let Some(t) = decode_cover_thumbnail(&data, COVER_THUMB_DIM) {
                    let _ = self.conn.execute(
                        "UPDATE covers SET thumb_w = ?2, thumb_h = ?3, thumb_rgba = ?4 WHERE hash = ?1",
                        params![h, t.width as i64, t.height as i64, &t.rgba],
                    );
                    first_thumb = Some(t);
                }
            }
            let pic_type = CoverKind::from_label(&kind_str);
            covers.push(CoverArt::from_bytes_full(pic_type, mime, desc, data));
        }
        Some((covers, first_thumb))
    }

    pub fn upsert_track(&mut self, track: &Track, covers: Option<&[CoverArt]>) -> Result<(), String> {
        self.upsert_batch(&[(track, covers)])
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
            let mut cov_exists_stmt = tx
                .prepare_cached("SELECT 1 FROM covers WHERE hash = ?1")
                .map_err(|e| format!("Prepare cover exists check failed: {e}"))?;
            let mut cov_stmt = tx
                .prepare_cached(
                    "INSERT OR IGNORE INTO covers (hash, pic_type, mime_type, description, data, thumb_w, thumb_h, thumb_rgba)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                )
                .map_err(|e| format!("Prepare cover insert failed: {e}"))?;
            let mut file_stmt = tx
                .prepare_cached(
                    "INSERT INTO files (
                         path, mtime_ns, file_size, tag_data_json, properties_json,
                         tag_summary, tag_read, cover_hashes_json, file_mod_date, file_create_date,
                         dir_path, title, artist, album, album_artist, genre, year
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                     ON CONFLICT(path) DO UPDATE SET
                         mtime_ns = excluded.mtime_ns,
                         file_size = excluded.file_size,
                         tag_data_json = excluded.tag_data_json,
                         properties_json = excluded.properties_json,
                         tag_summary = excluded.tag_summary,
                         tag_read = excluded.tag_read,
                         cover_hashes_json = excluded.cover_hashes_json,
                         file_mod_date = excluded.file_mod_date,
                         file_create_date = excluded.file_create_date,
                         dir_path = excluded.dir_path,
                         title = excluded.title,
                         artist = excluded.artist,
                         album = excluded.album,
                         album_artist = excluded.album_artist,
                         genre = excluded.genre,
                         year = excluded.year",
                )
                .map_err(|e| format!("Prepare file upsert failed: {e}"))?;

            let mut seen_hashes = HashSet::new();
            for (track, covers) in items {
                let (mtime_ns, file_size) = Self::file_mtime_and_size(&track.path)?;
                let key = normalize_path_key(&track.path);
                let dir_key = normalize_dir_key(&track.path);
                let cover_hashes: Vec<String> = if let Some(list) = covers {
                    let mut hashes = Vec::with_capacity(list.len());
                    for art in *list {
                        let h = hash_cover(art);
                        if seen_hashes.insert(h.clone()) {
                            let already: Option<i64> = cov_exists_stmt
                                .query_row(params![h], |r| r.get(0))
                                .optional()
                                .map_err(|e| format!("Failed checking existing cover: {e}"))?;
                            if already.is_none() {
                                insert_cover_with_thumb(&mut cov_stmt, art)?;
                            }
                        }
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
                            let parsed: Vec<String> = serde_json::from_str(&j).map_err(|e| {
                                format!("Corrupt existing cover_hashes_json in batch: {e}")
                            })?;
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

                let t = &track.current_tags;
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
                        track.file_create_date,
                        dir_key,
                        t.title.trim(),
                        t.artist.trim(),
                        t.album.trim(),
                        t.album_artist.trim(),
                        t.genre.trim(),
                        t.year.trim(),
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
        let new_dir = normalize_dir_key(new_path);
        self.conn
            .execute(
                "UPDATE OR REPLACE files SET path = ?2, dir_path = ?3 WHERE path = ?1",
                params![old_key, new_key, new_dir],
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
                .prepare_cached(
                    "UPDATE OR REPLACE files SET path = ?2, dir_path = ?3 WHERE path = ?1",
                )
                .map_err(|e| {
                    tracing::warn!(error = %e, "Failed preparing batch rename in library DB");
                    format!("Failed preparing batch rename: {e}")
                })?;
            for (old_p, new_p) in moves {
                let old_key = normalize_path_key(old_p);
                let new_key = normalize_path_key(new_p);
                let new_dir = normalize_dir_key(new_p);
                stmt.execute(params![old_key, new_key, new_dir]).map_err(|e| {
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

    pub fn rename_dir_prefix(&self, old_dir: &Path, new_dir: &Path) -> Result<(), String> {
        let old_key = normalize_path_key(old_dir);
        let new_key = normalize_path_key(new_dir);
        let old_prefix = format!("{old_key}/");
        let new_prefix = format!("{new_key}/");

        let mut stmt = self
            .conn
            .prepare("SELECT path, dir_path FROM files WHERE dir_path = ?1 OR dir_path LIKE ?2")
            .map_err(|e| format!("Prepare dir prefix rename failed: {e}"))?;
        let like_arg = format!("{old_prefix}%");
        let rows: Vec<(String, String)> = stmt
            .query_map(params![old_key, like_arg], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| format!("Query dir prefix rename failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read dir prefix row failed: {e}"))?;
        drop(stmt);

        if rows.is_empty() {
            return Ok(());
        }

        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("Begin dir prefix rename tx failed: {e}"))?;
        {
            let mut upd = tx
                .prepare_cached("UPDATE OR REPLACE files SET path = ?2, dir_path = ?3 WHERE path = ?1")
                .map_err(|e| format!("Prepare dir prefix update failed: {e}"))?;
            for (p, dp) in rows {
                let new_p = if let Some(rest) = p.strip_prefix(&old_prefix) {
                    format!("{new_prefix}{rest}")
                } else {
                    continue;
                };
                let new_dp = if dp == old_key {
                    new_key.clone()
                } else if let Some(rest) = dp.strip_prefix(&old_prefix) {
                    format!("{new_prefix}{rest}")
                } else {
                    dp
                };
                upd.execute(params![p, new_p, new_dp])
                    .map_err(|e| format!("Update dir prefix row failed: {e}"))?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Commit dir prefix rename tx failed: {e}"))
    }

    /// Queries distinct indexed tag values from the library DB ordered by frequency.
    pub fn query_tag_vocab(
        &self,
        field_name: &str,
        prefix: &str,
        limit: usize,
    ) -> Result<Vec<String>, String> {
        let col = match field_name.trim().to_ascii_uppercase().as_str() {
            "ARTIST" => "artist",
            "ALBUM" => "album",
            "ALBUMARTIST" | "ALBUM_ARTIST" | "ALBUM ARTIST" => "album_artist",
            "GENRE" => "genre",
            "TITLE" => "title",
            "YEAR" | "DATE" => "year",
            _ => return Ok(Vec::new()),
        };
        let trimmed = prefix.trim();
        let sql = if trimmed.is_empty() {
            format!(
                "SELECT {col} FROM files WHERE {col} != ''
                 GROUP BY {col} COLLATE NOCASE
                 ORDER BY COUNT(*) DESC, {col} COLLATE NOCASE ASC
                 LIMIT ?1"
            )
        } else {
            format!(
                "SELECT {col} FROM files WHERE {col} != '' AND {col} LIKE ?1 ESCAPE '\\'
                 GROUP BY {col} COLLATE NOCASE
                 ORDER BY COUNT(*) DESC, {col} COLLATE NOCASE ASC
                 LIMIT ?2"
            )
        };
        let mut stmt = self
            .conn
            .prepare(&sql)
            .map_err(|e| format!("Prepare tag vocab query failed: {e}"))?;
        let lim = limit.clamp(1, 200) as i64;
        let rows = if trimmed.is_empty() {
            stmt.query_map(params![lim], |r| r.get::<_, String>(0))
                .map_err(|e| format!("Execute tag vocab query failed: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Read tag vocab row failed: {e}"))?
        } else {
            let escaped = trimmed
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let pat = format!("%{escaped}%");
            stmt.query_map(params![pat, lim], |r| r.get::<_, String>(0))
                .map_err(|e| format!("Execute filtered tag vocab query failed: {e}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("Read filtered tag vocab row failed: {e}"))?
        };
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn dir_cache_vocab_and_predecoded_cover_thumb() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("idx.db");
        let music_dir = dir.path().join("album");
        fs::create_dir_all(&music_dir).unwrap();
        let f1 = music_dir.join("01.flac");
        let f2 = music_dir.join("02.flac");
        fs::write(&f1, b"fLaC").unwrap();
        fs::write(&f2, b"fLaC").unwrap();

        let png_1x1 = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let art = CoverArt::from_bytes_typed(CoverKind::Front, "image/png", png_1x1);

        let make_tr = |id: u64, p: PathBuf, artist: &str, genre: &str| Track {
            id,
            path: p.clone(),
            file_name: p.file_name().unwrap().to_string_lossy().to_string(),
            original_tags: TagData::default(),
            current_tags: TagData {
                title: format!("Title {id}"),
                artist: artist.to_string(),
                album: "Shared Album".to_string(),
                genre: genre.to_string(),
                ..Default::default()
            },
            original_has_cover: true,
            original_cover_count: 1,
            cover_edit: CoverEdit::Unchanged { cover_count: 1 },
            properties: AudioProperties::default(),
            tag_summary: "FLAC".to_string(),
            tag_read: "Vorbis".to_string(),
            file_size_bytes: 4,
            file_mod_date: String::new(),
            file_create_date: String::new(),
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        };

        let tr1 = make_tr(1, f1.clone(), "Boards of Canada", "IDM");
        let tr2 = make_tr(2, f2.clone(), "Boards of Canada", "Ambient");

        let mut db = LibraryDb::open(&db_path).unwrap();
        db.upsert_batch(&[
            (&tr1, Some(std::slice::from_ref(&art))),
            (&tr2, Some(std::slice::from_ref(&art))),
        ])
        .unwrap();

        let dir_map = db.load_dir_cache(&music_dir);
        assert_eq!(dir_map.len(), 2);
        let (mtime, size) = LibraryDb::file_mtime_and_size(&f1).unwrap();
        let row = dir_map.get(&normalize_path_key(&f1)).unwrap();
        let hit = LibraryDb::track_from_cached_row(row, &f1, mtime, size, 55).unwrap();
        assert_eq!(hit.current_tags.artist, "Boards of Canada");

        let (covs, thumb_opt) = db.get_covers_with_thumb(&f1).unwrap();
        assert_eq!(covs.len(), 1);
        let thumb = thumb_opt.expect("predecoded thumb must be cached");
        assert!(thumb.width > 0 && thumb.height > 0);
        assert_eq!(thumb.rgba.len(), (thumb.width * thumb.height * 4) as usize);

        let artists = db.query_tag_vocab("ARTIST", "boards", 10).unwrap();
        assert_eq!(artists, vec!["Boards of Canada".to_string()]);
    }
}
