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
) {
    let mut renamed = 0usize;
    let mut failed = 0usize;
    let mut moves = Vec::new();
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
                moves.push((track_id, old_path.clone(), new_path.clone()));
                emit(WorkerEvent::TrackRenamed {
                    track_id,
                    old_path,
                    new_path,
                });
            }
            Err(error) => {
                failed += 1;
                emit(WorkerEvent::TrackRenameError { track_id, error });
            }
        }
    }

    if move_companion_files && !dir_moves.is_empty() {
        move_companion_files_between_dirs(&dir_moves);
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
}

pub(super) fn handle_rename_directories(
    jobs: Vec<(PathBuf, PathBuf)>,
    emit: &impl Fn(WorkerEvent),
) {
    let mut renamed = 0usize;
    let mut failed = 0usize;
    for (old_dir, new_dir) in jobs {
        if old_dir == new_dir {
            continue;
        }
        let case_only = old_dir
            .to_string_lossy()
            .eq_ignore_ascii_case(&new_dir.to_string_lossy());
        if new_dir.exists() && !case_only {
            failed += 1;
            continue;
        }
        if let Some(parent) = new_dir.parent()
            && !parent.exists()
            && std::fs::create_dir_all(parent).is_err()
        {
            failed += 1;
            continue;
        }
        let ok = if case_only {
            if let Some(parent) = old_dir.parent() {
                let tmp = parent.join(format!(".__krate_dir_tmp_{}", std::process::id()));
                std::fs::rename(&old_dir, &tmp).is_ok()
                    && std::fs::rename(&tmp, &new_dir).is_ok()
            } else {
                false
            }
        } else {
            std::fs::rename(&old_dir, &new_dir).is_ok()
        };
        if ok {
            renamed += 1;
            emit(WorkerEvent::DirectoryRenamed { old_dir, new_dir });
        } else {
            failed += 1;
        }
    }
    emit(WorkerEvent::DirectoryRenameFinished { renamed, failed });
}

pub(super) fn handle_move_exact(
    jobs: Vec<(u64, PathBuf, PathBuf)>,
    label: String,
    emit: &impl Fn(WorkerEvent),
) {
    let mut renamed = 0usize;
    let mut failed = 0usize;

    for (track_id, old_path, target_path) in jobs {
        match rename_track_to_path(&old_path, &target_path) {
            Ok(new_path) => {
                renamed += 1;
                emit(WorkerEvent::TrackRenamed {
                    track_id,
                    old_path,
                    new_path,
                });
            }
            Err(error) => {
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
}

pub(super) fn handle_strip_tags(jobs: Vec<(u64, PathBuf)>, emit: &impl Fn(WorkerEvent)) {
    use rayon::prelude::*;
    let results: Vec<(u64, Result<String, String>)> = jobs
        .par_iter()
        .map(|(track_id, path)| (*track_id, strip_all_tags_from_path(path)))
        .collect();
    let mut stripped = 0usize;
    let mut failed = 0usize;
    for (track_id, res) in results {
        match res {
            Ok(summary) => {
                stripped += 1;
                emit(WorkerEvent::TagsStripped {
                    track_id,
                    tag_summary: summary,
                });
            }
            Err(error) => {
                failed += 1;
                emit(WorkerEvent::TrackSaveError { track_id, error });
            }
        }
    }
    emit(WorkerEvent::StripFinished { stripped, failed });
}

pub(super) fn handle_optimize_flac(paths: Vec<PathBuf>, emit: &impl Fn(WorkerEvent)) {
    use rayon::prelude::*;
    let results: Vec<Result<bool, String>> = paths
        .par_iter()
        .map(|p| optimize_flac_file(p, 4096))
        .collect();
    let mut optimized = 0usize;
    let mut skipped = 0usize;
    let mut failed = 0usize;
    for r in results {
        match r {
            Ok(true) => optimized += 1,
            Ok(false) => skipped += 1,
            Err(_) => failed += 1,
        }
    }
    emit(WorkerEvent::FlacOptimized {
        optimized,
        skipped,
        failed,
    });
}

pub(super) fn handle_delete_tracks(jobs: Vec<(u64, PathBuf)>, emit: &impl Fn(WorkerEvent)) {
    let mut deleted_ids = Vec::new();
    let mut failed = 0usize;
    for (id, path) in jobs {
        match delete_track_file(&path) {
            Ok(()) => deleted_ids.push(id),
            Err(error) => {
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
}

pub(super) fn handle_copy_or_move(
    jobs: Vec<(u64, PathBuf)>,
    dest_dir: PathBuf,
    copy_only: bool,
    emit: &impl Fn(WorkerEvent),
) {
    if copy_only {
        let mut copied = 0usize;
        let mut failed = 0usize;
        for (id, path) in jobs {
            match copy_track_to_dir(&path, &dest_dir) {
                Ok(_) => copied += 1,
                Err(error) => {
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
    } else {
        let mut moved = 0usize;
        let mut failed = 0usize;
        let mut moves = Vec::new();
        for (id, old_path) in jobs {
            match move_track_to_dir(&old_path, &dest_dir) {
                Ok(new_path) => {
                    moved += 1;
                    moves.push((id, old_path.clone(), new_path.clone()));
                    emit(WorkerEvent::TrackRenamed {
                        track_id: id,
                        old_path,
                        new_path,
                    });
                }
                Err(error) => {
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
    }
}

