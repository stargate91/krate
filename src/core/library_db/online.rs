use std::path::Path;

use rusqlite::{OptionalExtension, params};

use crate::core::model::CoverArt;
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary};

use super::{
    LibraryDb, hash_cover, insert_cover_with_thumb, normalize_path_key, unix_now_secs,
};

pub const ONLINE_CACHE_TTL_SECS: i64 = 14 * 24 * 3600;

impl LibraryDb {
    pub fn get_fingerprint(&self, path: &Path) -> Option<(u64, String)> {
        let (mtime_ns, file_size) = Self::file_mtime_and_size(path).ok()?;
        let key = normalize_path_key(path);
        let row: Option<(i64, i64, i64, String)> = self
            .conn
            .prepare_cached(
                "SELECT mtime_ns, file_size, duration_secs, fingerprint
                 FROM audio_fingerprints WHERE path = ?1",
            )
            .ok()?
            .query_row(params![key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()
            .ok()
            .flatten();

        let (db_mtime, db_size, duration_secs, fingerprint) = row?;
        if db_mtime == mtime_ns && db_size as u64 == file_size && duration_secs > 0 {
            Some((duration_secs as u64, fingerprint))
        } else {
            None
        }
    }

    pub fn upsert_fingerprint(
        &self,
        path: &Path,
        duration_secs: u64,
        fingerprint: &str,
    ) -> Result<(), String> {
        let (mtime_ns, file_size) = Self::file_mtime_and_size(path)?;
        let key = normalize_path_key(path);
        let now = unix_now_secs();
        self.conn
            .execute(
                "INSERT INTO audio_fingerprints (path, mtime_ns, file_size, duration_secs, fingerprint, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(path) DO UPDATE SET
                     mtime_ns = excluded.mtime_ns,
                     file_size = excluded.file_size,
                     duration_secs = excluded.duration_secs,
                     fingerprint = excluded.fingerprint,
                     updated_at = excluded.updated_at",
                params![key, mtime_ns, file_size as i64, duration_secs as i64, fingerprint, now],
            )
            .map_err(|e| format!("Failed caching audio fingerprint: {e}"))?;
        Ok(())
    }

    pub fn get_online_search(&self, cache_key: &str) -> Option<Vec<MbReleaseSummary>> {
        let now = unix_now_secs();
        let payload: Option<String> = self
            .conn
            .prepare_cached(
                "SELECT payload_json FROM online_cache
                 WHERE cache_key = ?1 AND kind = 'search' AND expires_at > ?2",
            )
            .ok()?
            .query_row(params![cache_key, now], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        let json = payload?;
        match serde_json::from_str(&json) {
            Ok(v) => Some(v),
            Err(e) => {
                tracing::warn!(cache_key, error = %e, "Corrupt online search cache JSON");
                None
            }
        }
    }

    pub fn put_online_search(
        &self,
        cache_key: &str,
        provider: &str,
        results: &[MbReleaseSummary],
    ) -> Result<(), String> {
        let now = unix_now_secs();
        let expires = now.saturating_add(ONLINE_CACHE_TTL_SECS);
        let payload_json = serde_json::to_string(results)
            .map_err(|e| format!("Serialize online search cache failed: {e}"))?;
        self.conn
            .execute(
                "INSERT INTO online_cache (cache_key, provider, kind, payload_json, cover_hashes_json, fetched_at, expires_at)
                 VALUES (?1, ?2, 'search', ?3, '[]', ?4, ?5)
                 ON CONFLICT(cache_key) DO UPDATE SET
                     provider = excluded.provider,
                     payload_json = excluded.payload_json,
                     fetched_at = excluded.fetched_at,
                     expires_at = excluded.expires_at",
                params![cache_key, provider, payload_json, now, expires],
            )
            .map_err(|e| format!("Failed storing online search cache: {e}"))?;
        Ok(())
    }

    pub fn get_online_release(
        &self,
        cache_key: &str,
    ) -> Option<(MbReleaseDetail, Option<Vec<CoverArt>>)> {
        let now = unix_now_secs();
        let row: Option<(String, String)> = self
            .conn
            .prepare_cached(
                "SELECT payload_json, cover_hashes_json FROM online_cache
                 WHERE cache_key = ?1 AND kind = 'release' AND expires_at > ?2",
            )
            .ok()?
            .query_row(params![cache_key, now], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .ok()
            .flatten();

        let (payload_json, hashes_json) = row?;
        let detail: MbReleaseDetail = match serde_json::from_str(&payload_json) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!(cache_key, error = %e, "Corrupt online release cache JSON");
                return None;
            }
        };
        let hashes: Option<Vec<String>> = serde_json::from_str(&hashes_json).ok();
        let covers = match hashes {
            Some(list) if !list.is_empty() => {
                let (loaded, _) = self.load_covers_by_hashes(&list)?;
                Some(loaded)
            }
            Some(_) => Some(Vec::new()),
            None => None,
        };
        Some((detail, covers))
    }

    pub fn put_online_release(
        &mut self,
        cache_key: &str,
        provider: &str,
        detail: &MbReleaseDetail,
        covers: Option<&[CoverArt]>,
    ) -> Result<(), String> {
        let now = unix_now_secs();
        let expires = now.saturating_add(ONLINE_CACHE_TTL_SECS);
        let payload_json = serde_json::to_string(detail)
            .map_err(|e| format!("Serialize online release cache failed: {e}"))?;

        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("Begin online release cache tx failed: {e}"))?;
        let hashes_json = if let Some(list) = covers {
            let mut hashes = Vec::with_capacity(list.len());
            {
                let mut cov_stmt = tx
                    .prepare_cached(
                        "INSERT OR IGNORE INTO covers (hash, pic_type, mime_type, description, data, thumb_w, thumb_h, thumb_rgba)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    )
                    .map_err(|e| format!("Prepare online cover cache insert failed: {e}"))?;
                let mut exists_stmt = tx
                    .prepare_cached("SELECT 1 FROM covers WHERE hash = ?1")
                    .map_err(|e| format!("Prepare online cover exists failed: {e}"))?;
                for art in list {
                    let h = hash_cover(art);
                    let exists: Option<i64> = exists_stmt
                        .query_row(params![h], |r| r.get(0))
                        .optional()
                        .map_err(|e| format!("Check online cover exists failed: {e}"))?;
                    if exists.is_none() {
                        insert_cover_with_thumb(&mut cov_stmt, art)?;
                    }
                    hashes.push(h);
                }
            }
            serde_json::to_string(&hashes)
                .map_err(|e| format!("Serialize online cover hashes failed: {e}"))?
        } else {
            "null".to_string()
        };

        tx.execute(
            "INSERT INTO online_cache (cache_key, provider, kind, payload_json, cover_hashes_json, fetched_at, expires_at)
             VALUES (?1, ?2, 'release', ?3, ?4, ?5, ?6)
             ON CONFLICT(cache_key) DO UPDATE SET
                 provider = excluded.provider,
                 payload_json = excluded.payload_json,
                 cover_hashes_json = excluded.cover_hashes_json,
                 fetched_at = excluded.fetched_at,
                 expires_at = excluded.expires_at",
            params![cache_key, provider, payload_json, hashes_json, now, expires],
        )
        .map_err(|e| format!("Failed storing online release cache: {e}"))?;

        tx.commit()
            .map_err(|e| format!("Commit online release cache tx failed: {e}"))
    }

    pub fn prune_expired_online_cache(&self, now_unix: i64) -> Result<usize, String> {
        self.conn
            .execute(
                "DELETE FROM online_cache WHERE expires_at <= ?1",
                params![now_unix],
            )
            .map_err(|e| format!("Failed pruning expired online cache: {e}"))
    }
}

