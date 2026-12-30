mod cache;
mod config;
mod history;
mod maintenance;
mod online;
mod prefs;
mod session;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use include_dir::{Dir, include_dir};
use rusqlite::{Connection, params};
use rusqlite_migration::{M, Migrations};

use crate::core::model::{CoverArt, decode_cover_thumbnail};

pub use cache::CachedFileRow;
pub use history::{HistoryItem, HistoryKind};
pub use maintenance::LibraryStats;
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
}
