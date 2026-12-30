use std::path::Path;

use rusqlite::{OptionalExtension, params};

use crate::core::cover_ops::{cover_content_key, decode_cover_thumbnail};
use crate::core::model::{CoverArt, CoverKind, DecodedThumb};

use super::{COVER_THUMB_DIM, LibraryDb, normalize_path_key};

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

pub(crate) fn insert_cover_with_thumb(
    stmt: &mut rusqlite::Statement<'_>,
    hash: &str,
    art: &CoverArt,
    predecoded_thumb: Option<Option<&DecodedThumb>>,
) -> Result<(), String> {
    let owned_thumb;
    let thumb_ref = match predecoded_thumb {
        Some(t) => t,
        None => {
            owned_thumb = decode_cover_thumbnail(&art.data, COVER_THUMB_DIM);
            owned_thumb.as_ref()
        }
    };
    let (tw, th, trgba) = match thumb_ref {
        Some(t) => (Some(t.width as i64), Some(t.height as i64), Some(t.rgba.as_slice())),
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
    Ok(())
}

impl LibraryDb {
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

    fn decode_and_backfill_thumb(&self, hash: &str, data: &[u8]) -> Option<DecodedThumb> {
        let thumb = decode_cover_thumbnail(data, COVER_THUMB_DIM)?;
        let _ = self.conn.execute(
            "UPDATE covers SET thumb_w = ?2, thumb_h = ?3, thumb_rgba = ?4 WHERE hash = ?1",
            params![hash, thumb.width as i64, thumb.height as i64, &thumb.rgba],
        );
        Some(thumb)
    }

    pub(crate) fn load_covers_by_hashes(
        &self,
        hashes: &[String],
    ) -> Option<(Vec<CoverArt>, Option<DecodedThumb>)> {
        type CoverRow = (
            String,
            String,
            String,
            Vec<u8>,
            Option<i64>,
            Option<i64>,
            Option<Vec<u8>>,
        );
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
                first_thumb = match (tw, th, trgba) {
                    (Some(w), Some(h_px), Some(rgba)) if w > 0 && h_px > 0 => Some(DecodedThumb {
                        key: cover_content_key(&data),
                        width: w as u32,
                        height: h_px as u32,
                        rgba,
                    }),
                    _ => self.decode_and_backfill_thumb(h, &data),
                };
            }
            let pic_type = CoverKind::from_label(&kind_str);
            covers.push(CoverArt::from_bytes_full(pic_type, mime, desc, data));
        }
        Some((covers, first_thumb))
    }
}

