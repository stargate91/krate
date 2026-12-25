use super::cover_export::export_covers_batch;
use crate::core::actions::CoverBatchAction;
use crate::core::cover_ops::{adjust_cover_image_with_budget, load_cover_from_image_file_typed};
use crate::core::fs_ops::resolve_cover_import_path;
use crate::core::io::read_covers_from_disk;
use crate::core::model::{CoverArt, CoverEdit, CoverKind, Track};
use crate::core::pattern::format_track_template;

pub struct CoverBatchResult {
    pub processed: usize,
    pub failed: usize,
    pub summary: String,
}

pub(super) fn load_effective_covers(track: &Track) -> Vec<CoverArt> {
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
            use std::collections::HashMap;
            use std::path::PathBuf;
            let mut img_cache: HashMap<PathBuf, CoverArt> = HashMap::new();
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
                let loaded = if let Some(cached) = img_cache.get(&img_path) {
                    Ok(cached.clone())
                } else {
                    load_cover_from_image_file_typed(&img_path, pic_type).inspect(|art| {
                        img_cache.insert(img_path.clone(), art.clone());
                    })
                };
                match loaded {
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
        } => export_covers_batch(
            tracks,
            &pattern,
            filter_kind,
            export_all,
            overwrite_mode,
            skip_duplicates,
        ),
        CoverBatchAction::AdjustCover {
            max_dim,
            target_format,
            quality,
            max_size_kb,
            filter_kind,
        } => {
            use rayon::prelude::*;
            type AdjustCoverResult = (u64, Option<Result<Vec<CoverArt>, ()>>);
            let results: Vec<AdjustCoverResult> = tracks
                .par_iter()
                .map(|tr| {
                    let covers = load_effective_covers(tr);
                    if covers.is_empty() {
                        return (tr.id, None);
                    }
                    let mut adjusted = Vec::with_capacity(covers.len());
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
                            Err(_) => return (tr.id, Some(Err(()))),
                        }
                    }
                    (tr.id, Some(Ok(adjusted)))
                })
                .collect();

            for (id, res_opt) in results {
                match res_opt {
                    None => {}
                    Some(Ok(adjusted)) => {
                        processed += 1;
                        on_track_updated(id, adjusted);
                    }
                    Some(Err(())) => {
                        failed += 1;
                    }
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

