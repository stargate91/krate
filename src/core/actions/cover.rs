use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::core::actions::{CoverBatchAction, CoverExportOverwrite};
use crate::core::cover_ops::{
    adjust_cover_image_with_budget, load_cover_from_image_file_typed, resolve_cover_import_path,
};
use crate::core::io::read_covers_from_disk;
use crate::core::model::{CoverArt, CoverEdit, CoverKind, Track};
use crate::core::pattern::format_track_template;

pub struct CoverBatchResult {
    pub processed: usize,
    pub failed: usize,
    pub summary: String,
}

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

fn load_effective_covers(track: &Track) -> Vec<CoverArt> {
    match &track.cover_edit {
        CoverEdit::Modified(list) => list.clone(),
        CoverEdit::Unchanged { .. } => read_covers_from_disk(&track.path).unwrap_or_default(),
    }
}

pub fn run_cover_batch(
    tracks: &[Track],
    action: CoverBatchAction,
    on_track_updated: &mut dyn FnMut(u64, Vec<CoverArt>),
) -> CoverBatchResult {
    let total = tracks.len().max(1);
    let mut processed = 0usize;
    let mut failed = 0usize;

    match action {
        CoverBatchAction::ImportFromFile {
            pattern,
            pic_type,
            delete_existing,
        } => {
            for (idx, tr) in tracks.iter().enumerate() {
                let Some(dir) = tr.path.parent() else {
                    failed += 1;
                    continue;
                };
                let evaluated = format_track_template(tr, idx + 1, total, &pattern, true);
                let Some(img_path) = resolve_cover_import_path(dir, &evaluated) else {
                    failed += 1;
                    continue;
                };
                match load_cover_from_image_file_typed(&img_path, pic_type) {
                    Ok(art) => {
                        let mut existing = if delete_existing {
                            Vec::new()
                        } else {
                            load_effective_covers(tr)
                        };
                        existing.retain(|c| c.pic_type != pic_type);
                        existing.push(art);
                        existing.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
                        processed += 1;
                        on_track_updated(tr.id, existing);
                    }
                    Err(_) => failed += 1,
                }
            }
            CoverBatchResult {
                processed,
                failed,
                summary: format!("Imported cover art on {processed} track(s) ({failed} skipped)."),
            }
        }
        CoverBatchAction::ExportToFile {
            pattern,
            filter_kind,
            export_all,
            overwrite_mode,
            skip_duplicates,
        } => {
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
                    let mut evaluated = format_track_template(tr, idx + 1, total, &pattern, true);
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
                        CoverExportOverwrite::Rename => {
                            next_non_colliding_cover_path(&base_out_path)
                        }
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
        CoverBatchAction::AdjustCover {
            max_dim,
            target_format,
            quality,
            max_size_kb,
            filter_kind,
        } => {
            for tr in tracks {
                let covers = load_effective_covers(tr);
                if covers.is_empty() {
                    continue;
                }
                let mut adjusted = Vec::with_capacity(covers.len());
                let mut err = false;
                for c in &covers {
                    if filter_kind.is_some_and(|fk| fk != c.pic_type) {
                        adjusted.push(c.clone());
                        continue;
                    }
                    match adjust_cover_image_with_budget(
                        c,
                        max_dim,
                        target_format,
                        quality,
                        max_size_kb,
                    ) {
                        Ok(next) => adjusted.push(next),
                        Err(_) => {
                            err = true;
                            break;
                        }
                    }
                }
                if err {
                    failed += 1;
                } else {
                    processed += 1;
                    on_track_updated(tr.id, adjusted);
                }
            }
            CoverBatchResult {
                processed,
                failed,
                summary: format!(
                    "Adjusted cover art on {processed} track(s) (Ctrl+S to save; {failed} failed)."
                ),
            }
        }
        CoverBatchAction::SetCoverProperties {
            pic_type,
            description,
            update_type,
            filter_kind,
        } => {
            for (idx, tr) in tracks.iter().enumerate() {
                let mut covers = load_effective_covers(tr);
                if covers.is_empty() {
                    continue;
                }
                let evaluated_desc = description
                    .as_ref()
                    .map(|tpl| format_track_template(tr, idx + 1, total, tpl, true));
                let mut modified_any = false;
                for c in &mut covers {
                    if filter_kind.is_some_and(|fk| fk != c.pic_type) {
                        continue;
                    }
                    if update_type {
                        c.pic_type = pic_type;
                        modified_any = true;
                    }
                    if let Some(ref desc) = evaluated_desc {
                        c.description = desc.clone();
                        modified_any = true;
                    }
                }
                if modified_any {
                    processed += 1;
                    on_track_updated(tr.id, covers);
                }
            }
            CoverBatchResult {
                processed,
                failed,
                summary: format!(
                    "Updated cover properties on {processed} track(s) (Ctrl+S to save)."
                ),
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum CoverModifyOp {
    Append(CoverArt),
    RemoveAt(usize),
    SetKind { cover_idx: usize, kind: CoverKind },
}

/// Applies a single `CoverModifyOp` to an in-memory cover list.
/// Returns `true` if the list was modified.
pub fn apply_cover_modify_to_list(covers: &mut Vec<CoverArt>, op: &CoverModifyOp) -> bool {
    match op {
        CoverModifyOp::Append(art) => {
            covers.push(art.clone());
            true
        }
        CoverModifyOp::RemoveAt(idx) => {
            if covers.len() > 1 && *idx < covers.len() {
                covers.remove(*idx);
            } else {
                covers.clear();
            }
            true
        }
        CoverModifyOp::SetKind { cover_idx, kind } => {
            if let Some(art) = covers.get_mut(*cover_idx) {
                art.pic_type = *kind;
                true
            } else {
                false
            }
        }
    }
}

pub fn run_cover_modify(
    tracks: &[Track],
    op: &CoverModifyOp,
    on_track_updated: &mut dyn FnMut(u64, Vec<CoverArt>),
) -> CoverBatchResult {
    let mut processed = 0usize;
    let mut failed = 0usize;
    for tr in tracks {
        let mut covers = match &tr.cover_edit {
            CoverEdit::Modified(list) => list.clone(),
            CoverEdit::Unchanged { cover_count: 0 } => Vec::new(),
            CoverEdit::Unchanged { .. } => match read_covers_from_disk(&tr.path) {
                Ok(list) => list,
                Err(_) => {
                    failed += 1;
                    continue;
                }
            },
        };
        if apply_cover_modify_to_list(&mut covers, op) {
            processed += 1;
            on_track_updated(tr.id, covers);
        }
    }
    let summary = match op {
        CoverModifyOp::Append(_) => {
            format!("Added cover art on {processed} track(s) (Ctrl+S to save)")
        }
        CoverModifyOp::RemoveAt(_) => {
            format!("Removed cover art on {processed} track(s) (Ctrl+S to save)")
        }
        CoverModifyOp::SetKind { .. } => {
            format!("Updated cover type on {processed} track(s) (Ctrl+S to save)")
        }
    };
    CoverBatchResult {
        processed,
        failed,
        summary,
    }
}

