use std::path::PathBuf;

use crate::core::fs_ops::{
    copy_track_to_dir, delete_track_file, move_companion_files_between_dirs, move_track_to_dir,
    prune_empty_parent_dirs, rename_track_file, rename_track_to_path,
};
use crate::core::io::{optimize_flac_file, strip_all_tags_from_path};

use super::WorkerEvent;

pub(super) fn handle_rename(
    jobs: Vec<(u64, PathBuf, String)>,
    prune_empty_dirs: bool,
    move_companion_files: bool,
    emit: &impl Fn(WorkerEvent),
) -> Vec<(PathBuf, PathBuf)> {
    let mut renamed = 0usize;
    let mut failed = 0usize;
    let mut moves = Vec::new();
    let mut db_moves = Vec::new();
    let mut old_parents = Vec::new();
    let mut dir_moves = Vec::new();

    for (track_id, old_path, new_name) in jobs {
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
                moves.push((track_id, old_path.clone(), new_path.clone()));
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

    if move_companion_files && !dir_moves.is_empty() {
        let moved_comp = move_companion_files_between_dirs(&dir_moves);
        tracing::debug!(moved_comp, dirs = dir_moves.len(), "Moved companion files");
    }

    if prune_empty_dirs && !old_parents.is_empty() {
        prune_empty_parent_dirs(&old_parents);
    }

    emit(WorkerEvent::RenameFinished {
        renamed,
        failed,
        moves,
        record_history: true,
        label: "Tag -> Filename rename".to_string(),
    });
    db_moves
}

pub(super) fn handle_rename_directories(
    jobs: Vec<(PathBuf, PathBuf)>,
    emit: &impl Fn(WorkerEvent),
) -> Vec<(PathBuf, PathBuf)> {
    let mut renamed = 0usize;
    let mut failed = 0usize;
    let mut succeeded = Vec::new();
    for (old_dir, new_dir) in jobs {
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
    emit: &impl Fn(WorkerEvent),
) -> Vec<(PathBuf, PathBuf)> {
    let mut renamed = 0usize;
    let mut failed = 0usize;
    let mut db_moves = Vec::new();

    for (track_id, old_path, target_path) in jobs {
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

    emit(WorkerEvent::RenameFinished {
        renamed,
        failed,
        moves: Vec::new(),
        record_history: false,
        label,
    });
    db_moves
}

pub(super) fn handle_strip_tags(
    jobs: Vec<(u64, PathBuf)>,
    emit: &impl Fn(WorkerEvent),
) -> Vec<PathBuf> {
    use rayon::prelude::*;
    let results: Vec<(u64, &PathBuf, Result<String, String>)> = jobs
        .par_iter()
        .map(|(track_id, path)| (*track_id, path, strip_all_tags_from_path(path)))
        .collect();
    let mut stripped = 0usize;
    let mut failed = 0usize;
    let mut removed_paths = Vec::new();
    for (track_id, path, res) in results {
        match res {
            Ok(summary) => {
                stripped += 1;
                removed_paths.push(path.clone());
                emit(WorkerEvent::TagsStripped {
                    track_id,
                    tag_summary: summary,
                });
            }
            Err(error) => {
                tracing::warn!(track_id, error = %error, "Tag strip failed");
                failed += 1;
                emit(WorkerEvent::TrackSaveError { track_id, error });
            }
        }
    }
    emit(WorkerEvent::StripFinished { stripped, failed });
    removed_paths
}

pub(super) fn handle_optimize_flac(paths: Vec<PathBuf>, emit: &impl Fn(WorkerEvent)) {
    use rayon::prelude::*;
    let results: Vec<(&PathBuf, Result<bool, String>)> = paths
        .par_iter()
        .map(|p| (p, optimize_flac_file(p, 4096)))
        .collect();
    let mut optimized = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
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
    emit(WorkerEvent::FlacOptimized {
        optimized,
        skipped,
        failed,
    });
}

pub(super) fn handle_delete_tracks(
    jobs: Vec<(u64, PathBuf)>,
    emit: &impl Fn(WorkerEvent),
) -> Vec<PathBuf> {
    let mut deleted_ids = Vec::new();
    let mut deleted_paths = Vec::new();
    let mut failed = 0usize;
    for (id, path) in jobs {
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
    emit: &impl Fn(WorkerEvent),
) -> Vec<(PathBuf, PathBuf)> {
    if copy_only {
        let mut copied = 0usize;
        let mut failed = 0usize;
        for (id, path) in jobs {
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
        let mut moves = Vec::new();
        let mut db_moves = Vec::new();
        for (id, old_path) in jobs {
            match move_track_to_dir(&old_path, &dest_dir) {
                Ok(new_path) => {
                    moved += 1;
                    db_moves.push((old_path.clone(), new_path.clone()));
                    moves.push((id, old_path.clone(), new_path.clone()));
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
            moves,
            record_history: true,
            label: "Move files".to_string(),
        });
        db_moves
    }
}

