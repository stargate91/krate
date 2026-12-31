use super::cover_export::export_covers_batch;
use crate::core::actions::CoverBatchAction;
use crate::core::cover_files::{load_cover_from_image_file_typed, resolve_cover_import_path};
use crate::core::cover_ops::adjust_cover_image_with_budget;
use crate::core::io::read_covers_from_disk;
use crate::core::model::{CoverArt, CoverEdit, CoverKind, Track};
use crate::core::pattern::format_track_template;

pub struct CoverBatchResult {
    pub processed: usize,
    pub failed: usize,
    pub summary: String,
}

pub(super) fn load_effective_covers_res(track: &Track) -> Result<Vec<CoverArt>, String> {
    match &track.cover_edit {
        CoverEdit::Modified(list) => Ok(list.clone()),
        CoverEdit::Unchanged { cover_count: 0 } => Ok(Vec::new()),
        CoverEdit::Unchanged { .. } => read_covers_from_disk(&track.path),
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
                    tracing::warn!(path = %tr.path.display(), "Track has no parent directory for cover import");
                    failed += 1;
                    continue;
                };
                let evaluated = format_track_template(tr, idx + 1, total, &pattern, true);
                let Some(img_path) = resolve_cover_import_path(dir, &evaluated) else {
                    tracing::warn!(track = %tr.path.display(), pattern = %evaluated, "Could not resolve cover import path");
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
                            match load_effective_covers_res(tr) {
                                Ok(list) => list,
                                Err(e) => {
                                    tracing::warn!(path = %tr.path.display(), error = %e, "Failed reading existing covers before import");
                                    failed += 1;
                                    continue;
                                }
                            }
                        };
                        existing.retain(|c| c.pic_type != pic_type);
                        existing.push(art);
                        existing.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
                        processed += 1;
                        on_track_updated(tr.id, existing);
                    }
                    Err(e) => {
                        tracing::warn!(path = %img_path.display(), error = %e, "Failed loading cover image for import");
                        failed += 1;
                    }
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
            resize_mode,
            target_format,
            quality,
            max_size_kb,
            filter_kind,
        } => {
            use rayon::prelude::*;
            type AdjustCoverResult = (u64, Option<Result<Vec<CoverArt>, String>>);
            let results: Vec<AdjustCoverResult> = tracks
                .par_iter()
                .map(|tr| {
                    let covers = match load_effective_covers_res(tr) {
                        Ok(list) => list,
                        Err(e) => return (tr.id, Some(Err(e))),
                    };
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
                            resize_mode,
                            target_format,
                            quality,
                            max_size_kb,
                        ) {
                            Ok(next) => adjusted.push(next),
                            Err(e) => return (tr.id, Some(Err(e))),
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
                    Some(Err(e)) => {
                        tracing::warn!(track_id = id, error = %e, "Cover adjustment failed");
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
                let mut covers = match load_effective_covers_res(tr) {
                    Ok(list) => list,
                    Err(e) => {
                        tracing::warn!(path = %tr.path.display(), error = %e, "Failed reading covers for SetCoverProperties");
                        failed += 1;
                        continue;
                    }
                };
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
    ReplaceAt { cover_idx: usize, art: CoverArt },
    RemoveAt(usize),
    ClearAll,
    SetKind { cover_idx: usize, kind: CoverKind },
    SetDescription { cover_idx: usize, description: String },
}

/// Applies a single `CoverModifyOp` to an in-memory cover list.
/// Returns `true` if the list was modified.
pub fn apply_cover_modify_to_list(covers: &mut Vec<CoverArt>, op: &CoverModifyOp) -> bool {
    match op {
        CoverModifyOp::Append(art) => {
            covers.push(art.clone());
            true
        }
        CoverModifyOp::ReplaceAt { cover_idx, art } => {
            if let Some(slot) = covers.get_mut(*cover_idx) {
                let mut next = art.clone();
                next.pic_type = slot.pic_type;
                *slot = next;
                true
            } else if covers.is_empty() {
                covers.push(art.clone());
                true
            } else {
                tracing::warn!(cover_idx = *cover_idx, len = covers.len(), "Cover ReplaceAt index out of bounds; skipping");
                false
            }
        }
        CoverModifyOp::RemoveAt(idx) => {
            if *idx < covers.len() {
                covers.remove(*idx);
                true
            } else {
                tracing::warn!(idx = *idx, len = covers.len(), "Cover RemoveAt index out of bounds; skipping");
                false
            }
        }
        CoverModifyOp::ClearAll => {
            if covers.is_empty() {
                false
            } else {
                covers.clear();
                true
            }
        }
        CoverModifyOp::SetKind { cover_idx, kind } => {
            if let Some(art) = covers.get_mut(*cover_idx) {
                art.pic_type = *kind;
                true
            } else {
                tracing::warn!(cover_idx = *cover_idx, len = covers.len(), "Cover SetKind index out of bounds; skipping");
                false
            }
        }
        CoverModifyOp::SetDescription {
            cover_idx,
            description,
        } => {
            if let Some(art) = covers.get_mut(*cover_idx) {
                art.description = description.clone();
                true
            } else {
                tracing::warn!(cover_idx = *cover_idx, len = covers.len(), "Cover SetDescription index out of bounds; skipping");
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
                Err(e) => {
                    tracing::warn!(path = %tr.path.display(), error = %e, "Failed reading covers for modification");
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
        CoverModifyOp::ReplaceAt { .. } => {
            format!("Replaced cover art on {processed} track(s) (Ctrl+S to save)")
        }
        CoverModifyOp::RemoveAt(_) | CoverModifyOp::ClearAll => {
            format!("Removed cover art on {processed} track(s) (Ctrl+S to save)")
        }
        CoverModifyOp::SetKind { .. } => {
            format!("Updated cover type on {processed} track(s) (Ctrl+S to save)")
        }
        CoverModifyOp::SetDescription { .. } => {
            format!("Updated cover description on {processed} track(s) (Ctrl+S to save)")
        }
    };
    CoverBatchResult {
        processed,
        failed,
        summary,
    }
}

