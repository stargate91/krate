use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use rayon::prelude::*;
use rusqlite::params;

use super::LibraryDb;

#[derive(Debug, Clone, Default)]
pub struct LibraryStats {
    pub file_count: usize,
    pub cover_count: usize,
    pub db_size_bytes: u64,
}

enum DirListing {
    Names(HashSet<String>),
    Missing,
    FallbackStat,
}

fn read_dir_name_set(dir: &Path) -> DirListing {
    match fs::read_dir(dir) {
        Ok(rd) => {
            let mut names = HashSet::new();
            for ent in rd.flatten() {
                let raw = ent.file_name().to_string_lossy().into_owned();
                #[cfg(windows)]
                names.insert(raw.to_ascii_lowercase());
                #[cfg(not(windows))]
                names.insert(raw);
            }
            DirListing::Names(names)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DirListing::Missing,
        Err(_) => DirListing::FallbackStat,
    }
}

impl LibraryDb {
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

        let unique_dirs: Vec<String> = {
            let mut set = HashSet::new();
            for (p, _) in &rows {
                if let Some(parent) = Path::new(p).parent() {
                    set.insert(parent.to_string_lossy().into_owned());
                }
            }
            set.into_iter().collect()
        };
        let dir_listings: HashMap<String, DirListing> = unique_dirs
            .into_par_iter()
            .map(|d| {
                let listing = read_dir_name_set(Path::new(&d));
                (d, listing)
            })
            .collect();

        let exists_flags: Vec<bool> = rows
            .par_iter()
            .map(|(p, _)| {
                let path = Path::new(p);
                let Some(parent) = path.parent() else {
                    return path.exists();
                };
                let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                    return path.exists();
                };
                let parent_key = parent.to_string_lossy();
                match dir_listings.get(parent_key.as_ref()) {
                    Some(DirListing::Names(set)) => {
                        #[cfg(windows)]
                        {
                            set.contains(&fname.to_ascii_lowercase())
                        }
                        #[cfg(not(windows))]
                        {
                            set.contains(fname)
                        }
                    }
                    Some(DirListing::Missing) => false,
                    _ => path.exists(),
                }
            })
            .collect();

        let mut missing_paths = Vec::new();
        let mut referenced_hashes: HashSet<String> = HashSet::new();
        for ((p, hashes_json), exists) in rows.into_iter().zip(exists_flags) {
            if exists {
                let hashes = serde_json::from_str::<Vec<String>>(&hashes_json).map_err(|e| {
                    format!("Corrupt cover hash list for '{p}' in library DB: {e}")
                })?;
                referenced_hashes.extend(hashes);
            } else {
                missing_paths.push(p);
            }
        }

        let removed_files = missing_paths.len();
        let orphaned_hashes = self.find_orphaned_cover_hashes(&referenced_hashes)?;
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

    /// Clears cache tables (`files` and `covers`) while preserving user settings, UI prefs, and history.
    pub fn clear(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "DELETE FROM files;
                 DELETE FROM covers;
                 VACUUM;",
            )
            .map_err(|e| format!("Failed to clear library cache tables: {e}"))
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

    fn find_orphaned_cover_hashes(&self, referenced: &HashSet<String>) -> Result<Vec<String>, String> {
        let mut cov_stmt = self
            .conn
            .prepare("SELECT hash FROM covers")
            .map_err(|e| format!("Query library covers failed: {e}"))?;
        let all_hashes: Vec<String> = cov_stmt
            .query_map([], |r| r.get(0))
            .map_err(|e| format!("Iterate library covers failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read library cover row failed: {e}"))?;
        Ok(all_hashes
            .into_iter()
            .filter(|h| !referenced.contains(h))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::library_db::UI_PREF_LAST_EDIT_FIELD;
    use crate::core::model::{AudioProperties, CoverArt, CoverKind, SharedTagData, TagData, Track};
    use crate::core::settings::AppSettings;

    #[test]
    fn clear_preserves_settings_and_prefs() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("state.db");
        let audio_path = dir.path().join("song.flac");
        fs::write(&audio_path, b"fLaC").unwrap();

        let mut db = LibraryDb::open(&db_path).unwrap();
        let mut settings = AppSettings::default();
        settings.patterns.playlist_batch_pattern = "custom.m3u8".to_string();
        settings.presets.custom_genres = vec!["Synthpop".to_string()];
        db.save_app_settings(&settings).unwrap();

        db.set_ui_pref(UI_PREF_LAST_EDIT_FIELD, &"TITLE".to_string())
            .unwrap();

        let tr = Track {
            id: 1,
            path: audio_path.clone(),
            file_name: "song.flac".to_string(),
            original_tags: SharedTagData::default(),
            current_tags: SharedTagData::from(TagData {
                title: "Cached".to_string(),
                artist: "Artist".to_string(),
                ..Default::default()
            }),
            original_has_cover: false,
            original_cover_count: 0,
            cover_edit: crate::core::model::CoverEdit::Unchanged { cover_count: 0 },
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
        let art = CoverArt::from_bytes_typed(CoverKind::Front, "image/png", vec![1, 2, 3, 4]);
        db.upsert_track(&tr, Some(std::slice::from_ref(&art))).unwrap();

        db.clear().unwrap();

        assert_eq!(db.stats(&db_path).file_count, 0);
        assert_eq!(db.stats(&db_path).cover_count, 0);

        let loaded_settings = db.load_app_settings().unwrap().unwrap();
        assert_eq!(loaded_settings.patterns.playlist_batch_pattern, "custom.m3u8");
        assert_eq!(loaded_settings.presets.custom_genres, vec!["Synthpop".to_string()]);
        assert_eq!(
            db.get_ui_pref::<String>(UI_PREF_LAST_EDIT_FIELD).unwrap(),
            "TITLE"
        );
    }
}

