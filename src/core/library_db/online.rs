use std::path::Path;

use rusqlite::{OptionalExtension, params};

use crate::core::model::CoverArt;
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary};

use super::covers::{hash_cover, insert_cover_with_thumb};
use super::{LibraryDb, normalize_path_key, unix_now_secs};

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
                        insert_cover_with_thumb(&mut cov_stmt, &h, art, None)?;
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::core::model::CoverKind;
    use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

    #[test]
    fn online_cache_and_fingerprint_roundtrip_and_expiry() {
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
}

