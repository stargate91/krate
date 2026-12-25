use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::cover::{CoverBatchResult, load_effective_covers};
use crate::core::actions::CoverExportOverwrite;
use crate::core::model::{CoverArt, CoverKind, Track};
use crate::core::pattern::format_track_template;

fn next_non_colliding_cover_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("cover");
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
    let parent = path.parent().unwrap_or(Path::new(""));
    for n in 2..10_000 {
        let cand = parent.join(format!("{stem}_{n}.{ext}"));
        if !cand.exists() {
            return cand;
        }
    }
    path.to_path_buf()
}

fn cover_content_signature(bytes: &[u8]) -> (usize, u64) {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    (bytes.len(), h)
}

pub(super) fn export_covers_batch(
    tracks: &[Track],
    pattern: &str,
    filter_kind: Option<CoverKind>,
    export_all: bool,
    overwrite_mode: CoverExportOverwrite,
    skip_duplicates: bool,
) -> CoverBatchResult {
    let total = tracks.len().max(1);
    let mut processed = 0usize;
    let mut failed = 0usize;
    let mut seen_sigs_by_dir: HashMap<PathBuf, HashSet<(usize, u64)>> = HashMap::new();

    for (idx, tr) in tracks.iter().enumerate() {
        let covers: Vec<CoverArt> = load_effective_covers(tr)
            .into_iter()
            .filter(|c| filter_kind.is_none_or(|fk| fk == c.pic_type))
            .collect();

        if covers.is_empty() {
            failed += 1;
            continue;
        }
        let to_export: Vec<CoverArt> = if export_all {
            covers
        } else {
            covers.into_iter().take(1).collect()
        };
        let multi = to_export.len() > 1;
        let mut track_ok = false;
        for (c_idx, art) in to_export.iter().enumerate() {
            let ext = match art.mime_type.as_str() {
                "image/png" => "png",
                "image/webp" => "webp",
                _ => "jpg",
            };
            let mut evaluated = format_track_template(tr, idx + 1, total, pattern, true);
            if multi {
                if let Some((stem, file_ext)) = evaluated.rsplit_once('.') {
                    evaluated = format!("{stem}_{}.{file_ext}", c_idx + 1);
                } else {
                    evaluated = format!("{evaluated}_{}", c_idx + 1);
                }
            }
            if !evaluated.to_ascii_lowercase().ends_with(&format!(".{ext}"))
                && Path::new(&evaluated).extension().is_none()
            {
                evaluated.push('.');
                evaluated.push_str(ext);
            }
            let base_out_path = if Path::new(&evaluated).is_absolute() {
                PathBuf::from(evaluated)
            } else if let Some(dir) = tr.path.parent() {
                dir.join(evaluated)
            } else {
                continue;
            };
            if let Some(parent) = base_out_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }

            if skip_duplicates {
                let sig = cover_content_signature(art.data.as_ref());
                let dir_key = base_out_path
                    .parent()
                    .unwrap_or(Path::new(""))
                    .to_path_buf();
                let set = seen_sigs_by_dir.entry(dir_key).or_default();
                if !set.insert(sig) {
                    continue;
                }
                if base_out_path.exists()
                    && let Ok(existing_bytes) = std::fs::read(&base_out_path)
                    && cover_content_signature(&existing_bytes) == sig
                {
                    continue;
                }
            }

            let final_path = match overwrite_mode {
                CoverExportOverwrite::Overwrite => base_out_path,
                CoverExportOverwrite::Skip => {
                    if base_out_path.exists() {
                        continue;
                    }
                    base_out_path
                }
                CoverExportOverwrite::Rename => next_non_colliding_cover_path(&base_out_path),
            };
            if std::fs::write(&final_path, art.data.as_ref()).is_ok() {
                track_ok = true;
            }
        }
        if track_ok {
            processed += 1;
        } else {
            failed += 1;
        }
    }

    CoverBatchResult {
        processed,
        failed,
        summary: format!("Exported cover art for {processed} track(s) ({failed} skipped)."),
    }
}

