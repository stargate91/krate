use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::core::date::format_system_time;
use crate::core::fs_ops::{
    copy_track_to_dir, delete_track_file, move_companion_files_between_dirs, move_track_to_dir,
    prune_empty_parent_dirs, rename_track_file, rename_track_to_path,
};
use crate::core::io::{optimize_flac_file, read_covers_from_disk, strip_all_tags_from_path};
use crate::core::library_db::{
    LibraryDb, UndoRecordPayload, UndoRenameItemRecord, UndoTagItemRecord,
};
use crate::core::model::TagData;

use super::library::WorkerLibraryState;
use super::{RenameUndoMode, StripUndoJob, WorkerEvent};

fn file_label(path: &std::path::Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_rename(
    jobs: Vec<(u64, PathBuf, String)>,
    prune_empty_dirs: bool,
    move_companion_files: bool,
    undo_db_path: Option<PathBuf>,
    label: String,
    lib_state: &mut WorkerLibraryState,
    cancel_io: &AtomicBool,
    emit: &impl Fn(WorkerEvent),
) -> Vec<(PathBuf, PathBuf)> {
    let total = jobs.len();
    let mut renamed = 0usize;
    let mut failed = 0usize;
    let mut cancelled = false;
    let mut db_moves = Vec::new();
    let mut undo_moves = Vec::new();
    let mut old_parents = Vec::new();
    let mut dir_moves = Vec::new();

    for (idx, (track_id, old_path, new_name)) in jobs.into_iter().enumerate() {
        if cancel_io.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        emit(WorkerEvent::IoProgress {
            done: idx,
            total,
            current_file: file_label(&old_path),
            errors: failed,
        });
        match rename_track_file(&old_path, &new_name) {
            Ok(new_path) => {
                renamed += 1;
                if let Some(old_p) = old_path.parent() {
                    old_parents.push(old_p.to_path_buf());
                    if let Some(new_p) = new_path.parent()
                        && old_p != new_p
                    {
                        dir_moves.push((old_p.to_path_buf(), new_p.to_path_buf()));
                    }
                }
                db_moves.push((old_path.clone(), new_path.clone()));
                undo_moves.push(UndoRenameItemRecord {
                    old_path: old_path.clone(),
                    new_path: new_path.clone(),
                });
                emit(WorkerEvent::TrackRenamed {
                    track_id,
                    old_path,
                    new_path,
                });
            }
            Err(error) => {
                tracing::warn!(track_id, path = %old_path.display(), error = %error, "Track rename failed");
                failed += 1;
                emit(WorkerEvent::TrackRenameError { track_id, error });
            }
        }
    }
    emit(WorkerEvent::IoProgress {
        done: (renamed + failed).min(total),
        total,
        current_file: String::new(),
        errors: failed,
    });

    if move_companion_files && !dir_moves.is_empty() {
        let moved_comp = move_companion_files_between_dirs(&dir_moves);
        tracing::debug!(moved_comp, dirs = dir_moves.len(), "Moved companion files");
    }

    if prune_empty_dirs && !old_parents.is_empty() {
        prune_empty_parent_dirs(&old_parents);
    }

    let mut undo_labels = None;
    if let Some(ref db_path) = undo_db_path
        && let Ok(db) = lib_state.open_or_reuse(db_path)
    {
        if !undo_moves.is_empty()
            && let Err(e) = db.push_undo_step(&label, UndoRecordPayload::Rename(undo_moves))
        {
            tracing::warn!(error = %e, "Failed persisting SQLite undo step for rename");
        }
        undo_labels = db.undo_redo_labels().ok();
    }

    emit(WorkerEvent::RenameFinished {
        renamed,
        failed,
        cancelled,
        label,
        undo_labels,
    });
    db_moves
}

pub(super) fn handle_rename_directories(
    jobs: Vec<(PathBuf, PathBuf)>,
    cancel_io: &AtomicBool,
    emit: &impl Fn(WorkerEvent),
) -> Vec<(PathBuf, PathBuf)> {
    let total = jobs.len();
    let mut renamed = 0usize;
    let mut failed = 0usize;
    let mut succeeded = Vec::new();
    for (idx, (old_dir, new_dir)) in jobs.into_iter().enumerate() {
        if cancel_io.load(Ordering::Relaxed) {
            break;
        }
        emit(WorkerEvent::IoProgress {
            done: idx,
            total,
            current_file: file_label(&old_dir),
            errors: failed,
        });
        if old_dir == new_dir {
            continue;
        }
        let case_only = old_dir
            .to_string_lossy()
            .eq_ignore_ascii_case(&new_dir.to_string_lossy());
        if new_dir.exists() && !case_only {
            tracing::warn!(
                old = %old_dir.display(),
                new = %new_dir.display(),
                "Directory rename skipped: destination already exists"
            );
            failed += 1;
            continue;
        }
        if let Some(parent) = new_dir.parent()
            && !parent.exists()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            tracing::warn!(
                parent = %parent.display(),
                error = %e,
                "Directory rename failed: could not create parent directory"
            );
            failed += 1;
            continue;
        }
        let ok = if case_only {
            if let Some(parent) = old_dir.parent() {
                let tmp = parent.join(format!(".__krate_dir_tmp_{}", std::process::id()));
                match std::fs::rename(&old_dir, &tmp) {
                    Ok(()) => match std::fs::rename(&tmp, &new_dir) {
                        Ok(()) => true,
                        Err(e) => {
                            tracing::warn!(
                                tmp = %tmp.display(),
                                new = %new_dir.display(),
                                error = %e,
                                "Case-only directory rename second step failed"
                            );
                            if let Err(rb_err) = std::fs::rename(&tmp, &old_dir) {
                                tracing::error!(
                                    tmp = %tmp.display(),
                                    old = %old_dir.display(),
                                    error = %rb_err,
                                    "Failed to roll back temporary directory rename"
                                );
                            }
                            false
                        }
                    },
                    Err(e) => {
                        tracing::warn!(
                            old = %old_dir.display(),
                            tmp = %tmp.display(),
                            error = %e,
                            "Case-only directory rename temp step failed"
                        );
                        false
                    }
                }
            } else {
                tracing::warn!(old = %old_dir.display(), "Directory rename failed: missing parent");
                false
            }
        } else {
            match std::fs::rename(&old_dir, &new_dir) {
                Ok(()) => true,
                Err(e) => {
                    tracing::warn!(
                        old = %old_dir.display(),
                        new = %new_dir.display(),
                        error = %e,
                        "Directory rename failed"
                    );
                    false
                }
            }
        };
        if ok {
            renamed += 1;
            succeeded.push((old_dir.clone(), new_dir.clone()));
            emit(WorkerEvent::DirectoryRenamed { old_dir, new_dir });
        } else {
            failed += 1;
        }
    }
    emit(WorkerEvent::DirectoryRenameFinished { renamed, failed });
    succeeded
}

pub(super) fn handle_move_exact(
    jobs: Vec<(u64, PathBuf, PathBuf)>,
    label: String,
    undo_db_path: Option<PathBuf>,
    undo_mode: RenameUndoMode,
    lib_state: &mut WorkerLibraryState,
    cancel_io: &AtomicBool,
    emit: &impl Fn(WorkerEvent),
) -> Vec<(PathBuf, PathBuf)> {
    let total = jobs.len();
    let mut renamed = 0usize;
    let mut failed = 0usize;
    let mut cancelled = false;
    let mut db_moves = Vec::new();

    for (idx, (track_id, old_path, target_path)) in jobs.into_iter().enumerate() {
        if cancel_io.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        emit(WorkerEvent::IoProgress {
            done: idx,
            total,
            current_file: file_label(&old_path),
            errors: failed,
        });
        match rename_track_to_path(&old_path, &target_path) {
            Ok(new_path) => {
                renamed += 1;
                db_moves.push((old_path.clone(), new_path.clone()));
                emit(WorkerEvent::TrackRenamed {
                    track_id,
                    old_path,
                    new_path,
                });
            }
            Err(error) => {
                tracing::warn!(track_id, path = %old_path.display(), error = %error, "Exact track move failed");
                failed += 1;
                emit(WorkerEvent::TrackRenameError { track_id, error });
            }
        }
    }

    let mut undo_labels = None;
    if let Some(ref db_path) = undo_db_path
        && let Ok(db) = lib_state.open_or_reuse(db_path)
    {
        if let RenameUndoMode::ApplyUndo { new_cursor_id } = undo_mode
            && renamed > 0
            && let Err(e) = db.set_undo_cursor(new_cursor_id)
        {
            tracing::warn!(error = %e, "Failed updating SQLite undo cursor after rename undo/redo");
        }
        undo_labels = db.undo_redo_labels().ok();
    }

    emit(WorkerEvent::RenameFinished {
        renamed,
        failed,
        cancelled,
        label,
        undo_labels,
    });
    db_moves
}

pub(super) fn handle_strip_tags(
    jobs: Vec<StripUndoJob>,
    undo_db_path: Option<PathBuf>,
    lib_state: &mut WorkerLibraryState,
    cancel_io: &AtomicBool,
    emit: &impl Fn(WorkerEvent),
) -> Vec<PathBuf> {
    use rayon::prelude::*;
    let total = jobs.len();
    let mut stripped = 0usize;
    let mut failed = 0usize;
    let mut cancelled = false;
    let mut removed_paths = Vec::new();
    let mut undo_items = Vec::new();
    let record_undo = undo_db_path.is_some();

    let mut done = 0usize;
    for chunk in jobs.chunks(4) {
        if cancel_io.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        if let Some(first) = chunk.first() {
            emit(WorkerEvent::IoProgress {
                done,
                total,
                current_file: file_label(&first.path),
                errors: failed,
            });
        }
        let results: Vec<(usize, Option<Vec<_>>, Result<String, String>)> = chunk
            .par_iter()
            .enumerate()
            .map(|(i, job)| {
                let before_covs = if record_undo {
                    job.before_covers
                        .clone()
                        .or_else(|| read_covers_from_disk(&job.path).ok())
                } else {
                    None
                };
                let res = strip_all_tags_from_path(&job.path);
                (i, before_covs, res)
            })
            .collect();

        for (i, before_covs, res) in results {
            let job = &chunk[i];
            match res {
                Ok(summary) => {
                    stripped += 1;
                    removed_paths.push(job.path.clone());
                    let file_mod_date = std::fs::metadata(&job.path)
                        .ok()
                        .map(|m| format_system_time(m.modified()))
                        .unwrap_or_default();
                    let after_mtime_ns = LibraryDb::file_mtime_and_size(&job.path)
                        .ok()
                        .map(|(m, _)| m);
                    if record_undo {
                        undo_items.push(UndoTagItemRecord {
                            path: job.path.clone(),
                            before_tags: job.before_tags.clone(),
                            after_tags: TagData::default(),
                            before_covers: before_covs,
                            after_covers: Some(Vec::new()),
                            after_mtime_ns,
                        });
                    }
                    emit(WorkerEvent::TagsStripped {
                        track_id: job.track_id,
                        tag_summary: summary,
                        file_mod_date,
                    });
                }
                Err(error) => {
                    tracing::warn!(track_id = job.track_id, error = %error, "Tag strip failed");
                    failed += 1;
                    emit(WorkerEvent::TrackSaveError {
                        track_id: job.track_id,
                        error,
                    });
                }
            }
        }
        done = (done + chunk.len()).min(total);
        emit(WorkerEvent::IoProgress {
            done,
            total,
            current_file: chunk
                .last()
                .map(|j| file_label(&j.path))
                .unwrap_or_default(),
            errors: failed,
        });
    }

    let mut undo_labels = None;
    if let Some(ref db_path) = undo_db_path
        && let Ok(db) = lib_state.open_or_reuse(db_path)
    {
        if !undo_items.is_empty()
            && let Err(e) = db.push_undo_step("Strip all tags", UndoRecordPayload::Tags(undo_items))
        {
            tracing::warn!(error = %e, "Failed persisting SQLite undo step for strip tags");
        }
        undo_labels = db.undo_redo_labels().ok();
    }

    emit(WorkerEvent::StripFinished {
        stripped,
        failed,
        cancelled,
        undo_labels,
    });
    removed_paths
}

pub(super) fn handle_optimize_flac(
    paths: Vec<PathBuf>,
    cancel_io: &AtomicBool,
    emit: &impl Fn(WorkerEvent),
) {
    use rayon::prelude::*;
    let total = paths.len();
    let mut optimized = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    let mut done = 0usize;

    for chunk in paths.chunks(4) {
        if cancel_io.load(Ordering::Relaxed) {
            break;
        }
        if let Some(first) = chunk.first() {
            emit(WorkerEvent::IoProgress {
                done,
                total,
                current_file: file_label(first),
                errors: failed,
            });
        }
        let results: Vec<(&PathBuf, Result<bool, String>)> = chunk
            .par_iter()
            .map(|p| (p, optimize_flac_file(p, 4096)))
            .collect();
        for (p, r) in results {
            match r {
                Ok(true) => optimized += 1,
                Ok(false) => skipped += 1,
                Err(err) => {
                    tracing::warn!(path = %p.display(), error = %err, "FLAC optimization failed");
                    failed += 1;
                }
            }
        }
        done = (done + chunk.len()).min(total);
        emit(WorkerEvent::IoProgress {
            done,
            total,
            current_file: chunk.last().map(|p| file_label(p)).unwrap_or_default(),
            errors: failed,
        });
    }
    emit(WorkerEvent::FlacOptimized {
        optimized,
        skipped,
        failed,
    });
}

pub(super) fn handle_delete_tracks(
    jobs: Vec<(u64, PathBuf)>,
    cancel_io: &AtomicBool,
    emit: &impl Fn(WorkerEvent),
) -> Vec<PathBuf> {
    let total = jobs.len();
    let mut deleted_ids = Vec::new();
    let mut deleted_paths = Vec::new();
    let mut failed = 0usize;
    for (idx, (id, path)) in jobs.into_iter().enumerate() {
        if cancel_io.load(Ordering::Relaxed) {
            break;
        }
        emit(WorkerEvent::IoProgress {
            done: idx,
            total,
            current_file: file_label(&path),
            errors: failed,
        });
        match delete_track_file(&path) {
            Ok(()) => {
                deleted_ids.push(id);
                deleted_paths.push(path);
            }
            Err(error) => {
                tracing::warn!(track_id = id, path = %path.display(), error = %error, "Track deletion failed");
                failed += 1;
                emit(WorkerEvent::TrackSaveError {
                    track_id: id,
                    error,
                });
            }
        }
    }
    emit(WorkerEvent::TracksDeleted {
        deleted_ids,
        failed,
    });
    deleted_paths
}

pub(super) fn handle_copy_or_move(
    jobs: Vec<(u64, PathBuf)>,
    dest_dir: PathBuf,
    copy_only: bool,
    cancel_io: &AtomicBool,
    emit: &impl Fn(WorkerEvent),
) -> Vec<(PathBuf, PathBuf)> {
    let total = jobs.len();
    if copy_only {
        let mut copied = 0usize;
        let mut failed = 0usize;
        for (idx, (id, path)) in jobs.into_iter().enumerate() {
            if cancel_io.load(Ordering::Relaxed) {
                break;
            }
            emit(WorkerEvent::IoProgress {
                done: idx,
                total,
                current_file: file_label(&path),
                errors: failed,
            });
            match copy_track_to_dir(&path, &dest_dir) {
                Ok(_) => copied += 1,
                Err(error) => {
                    tracing::warn!(track_id = id, path = %path.display(), error = %error, "Track copy failed");
                    failed += 1;
                    emit(WorkerEvent::TrackRenameError {
                        track_id: id,
                        error,
                    });
                }
            }
        }
        emit(WorkerEvent::TracksCopied {
            copied,
            failed,
            dest_dir,
        });
        Vec::new()
    } else {
        let mut moved = 0usize;
        let mut failed = 0usize;
        let mut cancelled = false;
        let mut db_moves = Vec::new();
        for (idx, (id, old_path)) in jobs.into_iter().enumerate() {
            if cancel_io.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            emit(WorkerEvent::IoProgress {
                done: idx,
                total,
                current_file: file_label(&old_path),
                errors: failed,
            });
            match move_track_to_dir(&old_path, &dest_dir) {
                Ok(new_path) => {
                    moved += 1;
                    db_moves.push((old_path.clone(), new_path.clone()));
                    emit(WorkerEvent::TrackRenamed {
                        track_id: id,
                        old_path,
                        new_path,
                    });
                }
                Err(error) => {
                    tracing::warn!(track_id = id, path = %old_path.display(), error = %error, "Track move failed");
                    failed += 1;
                    emit(WorkerEvent::TrackRenameError {
                        track_id: id,
                        error,
                    });
                }
            }
        }
        emit(WorkerEvent::RenameFinished {
            renamed: moved,
            failed,
            cancelled,
            label: "Move files".to_string(),
            undo_labels: None,
        });
        db_moves
    }
}

