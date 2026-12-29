mod cache;
mod config;
mod online;
mod prefs;
mod session;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use include_dir::{Dir, include_dir};
use rusqlite::{Connection, params};
use rusqlite_migration::{M, Migrations};

use crate::core::model::{CoverArt, decode_cover_thumbnail};

pub use cache::CachedFileRow;
pub use config::{HistoryItem, HistoryKind};
pub use prefs::{
    BatchDialogPrefs, ExportDialogPrefs, OnlineDialogPrefs, PlayerPrefs, UI_PREF_BATCH_DIALOG,
    UI_PREF_EXPORT_DIALOG, UI_PREF_LAST_EDIT_FIELD, UI_PREF_ONLINE_DIALOG, UI_PREF_PLAYER,
};
pub use session::{TagDraftRecord, WorkspaceSessionRecord};

static MIGRATIONS_DIR: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/migrations");
static MIGRATIONS: LazyLock<Migrations<'static>> = LazyLock::new(|| {
    let mut entries: Vec<(usize, &str, &'static str)> = MIGRATIONS_DIR
        .files()
        .filter_map(|file| {
            let name = file.path().file_name()?.to_str()?;
            if !name.to_ascii_lowercase().ends_with(".sql") {
                return None;
            }
            let prefix = name.split(['_', '-']).next()?;
            let ver: usize = prefix.parse().unwrap_or_else(|e| {
                panic!("Invalid SQL migration filename '{name}': expected numeric prefix ({e})")
            });
            let sql = file
                .contents_utf8()
                .unwrap_or_else(|| panic!("Migration '{name}' must be valid UTF-8"));
            Some((ver, name, sql))
        })
        .collect();
    entries.sort_by_key(|(ver, _, _)| *ver);
    for (idx, (ver, name, _)) in entries.iter().enumerate() {
        let expected = idx + 1;
        assert_eq!(
            *ver, expected,
            "SQL migration '{name}' has version {ver}, expected sequential {expected}"
        );
    }
    let steps: Vec<M<'static>> = entries.into_iter().map(|(_, _, sql)| M::up(sql)).collect();
    Migrations::new(steps)
});

pub(crate) const COVER_THUMB_DIM: u32 = 360;

#[derive(Debug, Clone, Default)]
pub struct LibraryStats {
    pub file_count: usize,
    pub cover_count: usize,
    pub db_size_bytes: u64,
}

pub struct LibraryDb {
    pub(crate) conn: Connection,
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

        let mut conn = Connection::open(db_path)
            .map_err(|e| format!("Failed to open library DB ({}): {e}", db_path.display()))?;
        conn.busy_timeout(Duration::from_millis(5000))
            .map_err(|e| format!("Failed setting SQLite busy_timeout: {e}"))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA foreign_keys = ON;",
        )
        .map_err(|e| format!("Failed to configure library DB pragmas: {e}"))?;

        MIGRATIONS
            .to_latest(&mut conn)
            .map_err(|e| format!("Failed to migrate library DB ({}): {e}", db_path.display()))?;

        Ok(Self { conn })
    }

    pub fn schema_version(&self) -> Result<i64, String> {
        self.conn
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .map_err(|e| format!("Failed to read library DB schema version: {e}"))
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

    pub fn cleanup_missing(&self) -> Result<(usize, usize), String> {
        let now = unix_now_secs();
        let _ = self.prune_expired_online_cache(now)?;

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

        // Preserve cover blobs referenced by active drafts or online cache entries.
        self.collect_cover_refs_from_column(
            "SELECT draft_cover_hashes_json FROM tag_drafts WHERE draft_cover_hashes_json IS NOT NULL",
            &mut referenced_hashes,
        )?;
        self.collect_cover_refs_from_column(
            "SELECT cover_hashes_json FROM online_cache",
            &mut referenced_hashes,
        )?;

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

    /// Clears cache tables (`files`, `audio_fingerprints`, `online_cache`, and unreferenced `covers`)
    /// while preserving user settings, UI prefs, history, workspace session, and unsaved drafts.
    pub fn clear(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "DELETE FROM files;
                 DELETE FROM audio_fingerprints;
                 DELETE FROM online_cache;",
            )
            .map_err(|e| format!("Failed to clear library cache tables: {e}"))?;

        let mut keep_hashes = HashSet::new();
        self.collect_cover_refs_from_column(
            "SELECT draft_cover_hashes_json FROM tag_drafts WHERE draft_cover_hashes_json IS NOT NULL",
            &mut keep_hashes,
        )?;
        let orphaned = self.find_orphaned_cover_hashes(&keep_hashes)?;
        if !orphaned.is_empty() {
            let tx = self
                .conn
                .unchecked_transaction()
                .map_err(|e| format!("Begin cover clear transaction failed: {e}"))?;
            {
                let mut del = tx
                    .prepare_cached("DELETE FROM covers WHERE hash = ?1")
                    .map_err(|e| format!("Prepare cover clear failed: {e}"))?;
                for h in orphaned {
                    del.execute(params![h])
                        .map_err(|e| format!("Delete cover during clear failed: {e}"))?;
                }
            }
            tx.commit()
                .map_err(|e| format!("Commit cover clear failed: {e}"))?;
        }

        self.conn
            .execute_batch("VACUUM;")
            .map_err(|e| format!("Failed to vacuum library DB: {e}"))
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

    fn collect_cover_refs_from_column(
        &self,
        sql: &str,
        out: &mut HashSet<String>,
    ) -> Result<(), String> {
        let mut stmt = self
            .conn
            .prepare(sql)
            .map_err(|e| format!("Prepare cover ref query failed: {e}"))?;
        let rows: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .map_err(|e| format!("Iterate cover refs failed: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Read cover ref row failed: {e}"))?;
        for json in rows {
            if let Ok(hashes) = serde_json::from_str::<Vec<String>>(&json) {
                out.extend(hashes);
            }
        }
        Ok(())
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

pub fn normalize_path_key(path: &Path) -> String {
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

pub(crate) fn normalize_dir_key(path: &Path) -> String {
    path.parent()
        .map(normalize_path_key)
        .unwrap_or_default()
}

pub(crate) fn hash_cover(art: &CoverArt) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x9e37_79b9_7f4a_7c15;
    let feed = |b: &[u8], s1: &mut u64, s2: &mut u64| {
        for &byte in b {
            *s1 ^= byte as u64;
            *s1 = s1.wrapping_mul(0x0100_0000_01b3);
            *s2 = s2
                .rotate_left(7)
                .wrapping_add(byte as u64)
                .wrapping_mul(0xbf58_476d_1ce4_e5b9);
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

pub(crate) fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().min(i64::MAX as u64) as i64)
        .unwrap_or(0)
}

pub(crate) fn insert_cover_with_thumb(
    stmt: &mut rusqlite::Statement<'_>,
    art: &CoverArt,
) -> Result<String, String> {
    let hash = hash_cover(art);
    let thumb = decode_cover_thumbnail(&art.data, COVER_THUMB_DIM);
    let (tw, th, trgba) = match thumb {
        Some(t) => (Some(t.width as i64), Some(t.height as i64), Some(t.rgba)),
        None => (None, None, None),
    };
    stmt.execute(params![
        hash,
        art.pic_type.label(),
        art.mime_type,
        art.description,
        art.data.as_slice(),
        tw,
        th,
        trgba
    ])
    .map_err(|e| format!("Failed to cache cover: {e}"))?;
    Ok(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{AudioProperties, CoverKind, TagData, Track};
    use crate::core::settings::AppSettings;
    use crate::core::sort::SortColumnSpec;

    #[test]
    fn migrations_are_valid() {
        MIGRATIONS.validate().expect("migrations must validate");
    }

    #[test]
    fn open_sets_latest_user_version_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("library.db");

        let db = LibraryDb::open(&db_path).unwrap();
        assert_eq!(db.schema_version().unwrap(), 6);
        drop(db);

        let db2 = LibraryDb::open(&db_path).unwrap();
        assert_eq!(db2.schema_version().unwrap(), 6);
    }

    #[test]
    fn open_fails_fast_when_db_version_is_newer_than_app() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("future.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("PRAGMA user_version = 99;").unwrap();
        }
        let err = match LibraryDb::open(&db_path) {
            Ok(_) => panic!("opening newer schema version must fail"),
            Err(e) => e,
        };
        assert!(err.contains("Failed to migrate library DB"), "unexpected error: {err}");
    }

    #[test]
    fn clear_preserves_settings_session_prefs_and_drafts() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("state.db");
        let audio_path = dir.path().join("song.flac");
        fs::write(&audio_path, b"fLaC").unwrap();

        let mut db = LibraryDb::open(&db_path).unwrap();
        let mut settings = AppSettings::default();
        settings.playlist_batch_pattern = "custom.m3u8".to_string();
        settings.custom_genres = vec!["Synthpop".to_string()];
        db.save_app_settings(&settings).unwrap();

        db.save_workspace_session(&WorkspaceSessionRecord {
            paths: vec![dir.path().to_path_buf()],
            filter_query: "artist:foo".to_string(),
            sort_stack: vec![SortColumnSpec::default()],
            manual_order_mode: false,
            selected_paths: vec![audio_path.clone()],
        })
        .unwrap();

        db.set_ui_pref(UI_PREF_PLAYER, &PlayerPrefs { volume: 0.42 })
            .unwrap();

        let mut tr = Track {
            id: 1,
            path: audio_path.clone(),
            file_name: "song.flac".to_string(),
            original_tags: TagData::default(),
            current_tags: TagData {
                title: "Draft Title".to_string(),
                artist: "Draft Artist".to_string(),
                ..Default::default()
            },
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
        let draft_art = CoverArt::from_bytes_typed(CoverKind::Front, "image/png", vec![1, 2, 3, 4]);
        db.upsert_tag_drafts_batch(&[(&tr, Some(std::slice::from_ref(&draft_art)))])
            .unwrap();

        // Also cache a file + online entry + fingerprint
        tr.current_tags.title = "Cached".to_string();
        db.upsert_track(&tr, None).unwrap();
        db.upsert_fingerprint(&audio_path, 180, "fp-abc").unwrap();

        db.clear().unwrap();

        assert_eq!(db.stats(&db_path).file_count, 0);
        // Cover referenced by draft is preserved
        assert_eq!(db.stats(&db_path).cover_count, 1);
        assert!(db.get_fingerprint(&audio_path).is_none());

        let loaded_settings = db.load_app_settings().unwrap().unwrap();
        assert_eq!(loaded_settings.playlist_batch_pattern, "custom.m3u8");
        assert_eq!(loaded_settings.custom_genres, vec!["Synthpop".to_string()]);
        let loaded_sess = db.load_workspace_session().unwrap().unwrap();
        assert_eq!(loaded_sess.filter_query, "artist:foo");
        assert_eq!(db.get_ui_pref::<PlayerPrefs>(UI_PREF_PLAYER).unwrap().volume, 0.42);
        let drafts = db.load_tag_drafts_map().unwrap();
        assert_eq!(drafts.len(), 1);
    }

    #[test]
    fn online_cache_and_fingerprint_roundtrip_and_expiry() {
        use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("online.db");
        let audio_path = dir.path().join("track.flac");
        fs::write(&audio_path, b"fLaC1234").unwrap();

        let mut db = LibraryDb::open(&db_path).unwrap();
        db.upsert_fingerprint(&audio_path, 212, "AQAA...fp").unwrap();
        let (dur, fp) = db.get_fingerprint(&audio_path).expect("fingerprint hit");
        assert_eq!(dur, 212);
        assert_eq!(fp, "AQAA...fp");

        let summaries = vec![MbReleaseSummary {
            id: "rel-1".to_string(),
            title: "Album X".to_string(),
            artist: "Artist Y".to_string(),
            date: "2024".to_string(),
            country: "US".to_string(),
            track_count: 10,
            score: 98,
            label: "Label".to_string(),
            catalog_no: "CAT-1".to_string(),
            ..Default::default()
        }];
        db.put_online_search("search|MusicBrainz|artist y|album x", "MusicBrainz", &summaries)
            .unwrap();
        let cached_search = db
            .get_online_search("search|MusicBrainz|artist y|album x")
            .expect("online search cache hit");
        assert_eq!(cached_search.len(), 1);
        assert_eq!(cached_search[0].id, "rel-1");

        let detail = MbReleaseDetail {
            id: "rel-1".to_string(),
            title: "Album X".to_string(),
            artist: "Artist Y".to_string(),
            year: "2024".to_string(),
            genre: "Electronic".to_string(),
            label: "Label".to_string(),
            catalog_no: "CAT-1".to_string(),
            country: "US".to_string(),
            barcode: "123".to_string(),
            release_type: "Album".to_string(),
            mb_album_id: "rel-1".to_string(),
            mb_artist_id: "art-1".to_string(),
            release_group_id: "rg-1".to_string(),
            tracks: vec![MbTrackEntry {
                disc: 1,
                position: 1,
                total_in_disc: 1,
                title: "Intro".to_string(),
                artist: "Artist Y".to_string(),
                length_ms: Some(180_000),
                recording_id: "rec-1".to_string(),
                track_mbid: "trk-1".to_string(),
                isrc: "US123".to_string(),
            }],
            disc_total: 1,
            credits: vec![],
            ..Default::default()
        };
        let png_1x1 = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let art = CoverArt::from_bytes_typed(CoverKind::Front, "image/png", png_1x1);
        db.put_online_release(
            "release|MusicBrainz|rel-1|cov=true",
            "MusicBrainz",
            &detail,
            Some(std::slice::from_ref(&art)),
        )
        .unwrap();

        let (loaded_det, loaded_covs) = db
            .get_online_release("release|MusicBrainz|rel-1|cov=true")
            .expect("online release hit");
        assert_eq!(loaded_det.title, "Album X");
        assert_eq!(loaded_covs.unwrap().len(), 1);

        let pruned = db
            .prune_expired_online_cache(unix_now_secs() + 100 * 24 * 3600)
            .unwrap();
        assert_eq!(pruned, 2);
        assert!(db.get_online_search("search|MusicBrainz|artist y|album x").is_none());
    }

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
            cover_edit: crate::core::model::CoverEdit::Unchanged { cover_count: 1 },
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

    #[test]
    fn granular_app_settings_isolates_corrupt_key_and_tracks_history() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("cfg.db");
        let mut db = LibraryDb::open(&db_path).unwrap();

        let mut s = AppSettings::default();
        s.playlist_batch_pattern = "p.m3u".to_string();
        s.recent_folders = vec!["C:/Music/A".to_string(), "C:/Music/B".to_string()];
        db.save_app_settings(&s).unwrap();

        // Corrupt just one unrelated key; all other settings must survive!
        db.conn
            .execute(
                "UPDATE app_config SET value_json = '{not valid' WHERE key = 'theme'",
                [],
            )
            .unwrap();

        let loaded = db.load_app_settings().unwrap().unwrap();
        assert_eq!(loaded.playlist_batch_pattern, "p.m3u");
        assert_eq!(loaded.theme, AppSettings::default().theme);

        db.record_history_item(HistoryKind::RecentFolder, "C:/Music/A", false)
            .unwrap();
        let items = db.list_history_items(HistoryKind::RecentFolder, 10).unwrap();
        assert_eq!(items[0].value, "C:/Music/A");
        assert!(items[0].use_count >= 2);
    }
}
