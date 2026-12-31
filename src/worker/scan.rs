use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rayon::prelude::*;

use crate::core::date::format_system_time;
use crate::core::io::{
    ReadOptions, SaveOptions, is_supported_audio, read_covers_from_disk,
    read_tracks_with_chapters_and_covers, save_track_with_options,
};
use crate::core::library_db::{
    CachedFileRow, LibraryDb, UndoRecordPayload, UndoTagItemRecord, normalize_path_key,
};
use crate::core::model::{CoverArt, CoverEdit, TagData, Track};

use super::library::WorkerLibraryState;
use super::{LibraryScanOptions, SaveUndoMode, WorkerEvent};

fn walk_dir_collect(
    dir: &Path,
    recursive: bool,
    cancel: &AtomicBool,
) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    if cancel.load(Ordering::Relaxed) {
        return (Vec::new(), Vec::new());
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            tracing::warn!(path = %dir.display(), error = %e, "Directory walk error during scan");
            return (
                Vec::new(),
                vec![(dir.to_path_buf(), format!("Directory traversal error: {e}"))],
            );
        }
    };

    let mut files = Vec::new();
    let mut subdirs = Vec::new();
    let mut errors = Vec::new();
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        match entry {
            Ok(ent) => {
                let Ok(ft) = ent.file_type() else {
                    continue;
                };
                if ft.is_symlink() {
                    continue;
                }
                let p = ent.path();
                if ft.is_file() && is_supported_audio(&p) {
                    files.push(p);
                } else if recursive && ft.is_dir() {
                    subdirs.push(p);
                }
            }
            Err(e) => {
                tracing::warn!(path = %dir.display(), error = %e, "Directory entry read error during scan");
                errors.push((dir.to_path_buf(), format!("Directory traversal error: {e}")));
            }
        }
    }

    if !subdirs.is_empty() && !cancel.load(Ordering::Relaxed) {
        let sub_results: Vec<(Vec<PathBuf>, Vec<(PathBuf, String)>)> = subdirs
            .par_iter()
            .map(|sub| walk_dir_collect(sub, true, cancel))
            .collect();
        for (sub_files, sub_errs) in sub_results {
            files.extend(sub_files);
            errors.extend(sub_errs);
        }
    }

    (files, errors)
}

fn collect_audio_files(
    paths: &[PathBuf],
    recursive: bool,
    cancel: &AtomicBool,
) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let mut files = Vec::new();
    let mut walk_errors = Vec::new();
    for root in paths {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if root.is_file() {
            if is_supported_audio(root) {
                files.push(root.clone());
            }
        } else if root.is_dir() {
            let (dir_files, dir_errs) = walk_dir_collect(root, recursive, cancel);
            files.extend(dir_files);
            walk_errors.extend(dir_errs);
        } else if !root.exists() {
            tracing::warn!(path = %root.display(), "Scan path does not exist");
            walk_errors.push((root.clone(), "Path does not exist.".to_string()));
        }
    }
    (files, walk_errors)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_scan(
    paths: &[PathBuf],
    append: bool,
    recursive: bool,
    options: &ReadOptions,
    library: &LibraryScanOptions,
    lib_state: &mut WorkerLibraryState,
    cancel: &AtomicBool,
    next_id: &AtomicU64,
    emit: &impl Fn(WorkerEvent),
) {
    let (files, walk_errors) = collect_audio_files(paths, recursive, cancel);
    let total = files.len();
    emit(WorkerEvent::ScanStarted {
        total_files: total,
        append,
    });

    if !walk_errors.is_empty() {
        emit(WorkerEvent::ScanBatch {
            tracks: Vec::new(),
            scanned: 0,
            total,
            errors: walk_errors.clone(),
        });
    }

    if cancel.load(Ordering::Relaxed) {
        emit(WorkerEvent::ScanFinished {
            total: 0,
            errors: walk_errors.len(),
            cancelled: true,
        });
        return;
    }

    let use_db = library.enabled && !options.list_chapters_as_files;
    let mut lib_db = if use_db {
        library.db_path.as_deref().and_then(|p| {
            match lib_state.open_or_reuse(p) {
                Ok(db) => Some(db),
                Err(e) => {
                    tracing::warn!(db_path = %p.display(), error = %e, "Failed to open library DB during scan; continuing without DB cache");
                    None
                }
            }
        })
    } else {
        None
    };
    let norm_include_dirs = LibraryDb::normalize_include_dirs(&library.include_dirs);
    let mut dir_caches: HashMap<PathBuf, HashMap<String, CachedFileRow>> = HashMap::new();

    let mut scanned = 0usize;
    let mut errors = walk_errors.len();
    const CHUNK_SIZE: usize = 250;

    for chunk in files.chunks(CHUNK_SIZE) {
        if cancel.load(Ordering::Relaxed) {
            emit(WorkerEvent::ScanFinished {
                total: scanned,
                errors,
                cancelled: true,
            });
            return;
        }

        if dir_caches.len() > 64 {
            let needed_dirs: std::collections::HashSet<PathBuf> = chunk
                .iter()
                .filter_map(|p| p.parent().map(PathBuf::from))
                .collect();
            dir_caches.retain(|k, _| needed_dirs.contains(k));
        }

        let has_lib_db = lib_db.is_some();
        if let Some(ref db) = lib_db {
            for path in chunk {
                if LibraryDb::should_cache_path_normalized(path, &norm_include_dirs) {
                    let parent = path.parent().map(PathBuf::from).unwrap_or_default();
                    dir_caches
                        .entry(parent.clone())
                        .or_insert_with(|| db.load_dir_cache(&parent));
                }
            }
        }

        let mut chunk_jobs: Vec<(&PathBuf, bool, Option<&CachedFileRow>)> =
            Vec::with_capacity(chunk.len());
        for path in chunk {
            let cache_this =
                has_lib_db && LibraryDb::should_cache_path_normalized(path, &norm_include_dirs);
            let cached_row = if cache_this {
                let parent = path.parent().map(PathBuf::from).unwrap_or_default();
                let norm_key = normalize_path_key(path);
                dir_caches.get(&parent).and_then(|m| m.get(&norm_key))
            } else {
                None
            };
            chunk_jobs.push((path, cache_this, cached_row));
        }

        // Keep `chunk_jobs` borrowing `dir_caches` only across `par_iter`, then extract owned outputs.
        enum ScanChunkOutcome {
            Hit(Track),
            Miss(PathBuf, Result<(Vec<Track>, Option<Vec<CoverArt>>, bool), String>),
        }
        let outcomes: Vec<ScanChunkOutcome> = chunk_jobs
            .par_iter()
            .map(|(path, cache_this, cached_row)| {
                if let Some(row) = cached_row
                    && let Ok((mtime_ns, file_size)) = LibraryDb::file_mtime_and_size(path)
                {
                    let id = next_id.fetch_add(1, Ordering::Relaxed);
                    if let Some(cached_track) =
                        LibraryDb::track_from_cached_row(row, path, mtime_ns, file_size, id)
                    {
                        return ScanChunkOutcome::Hit(cached_track);
                    }
                }
                let alloc = || next_id.fetch_add(1, Ordering::Relaxed);
                match read_tracks_with_chapters_and_covers(path, &alloc, options, *cache_this) {
                    Ok((ts, covs)) => {
                        let keep_covs =
                            if *cache_this && ts.len() == 1 && ts[0].subsong_index.is_none() {
                                covs
                            } else {
                                None
                            };
                        ScanChunkOutcome::Miss((*path).clone(), Ok((ts, keep_covs, *cache_this)))
                    }
                    Err(e) => ScanChunkOutcome::Miss((*path).clone(), Err(e)),
                }
            })
            .collect();

        let mut tracks = Vec::with_capacity(chunk.len());
        let mut batch_errors = Vec::new();
        let mut to_cache_indices: Vec<(usize, Option<Vec<CoverArt>>)> = Vec::new();
        for outcome in outcomes {
            scanned += 1;
            match outcome {
                ScanChunkOutcome::Hit(cached_track) => {
                    tracks.push(cached_track);
                }
                ScanChunkOutcome::Miss(path, res) => match res {
                    Ok((ts, covs, cache_this)) => {
                        let start_idx = tracks.len();
                        let should_cache =
                            has_lib_db && cache_this && ts.len() == 1 && ts[0].subsong_index.is_none();
                        tracks.extend(ts);
                        if should_cache {
                            to_cache_indices.push((start_idx, covs));
                        }
                    }
                    Err(err) => {
                        tracing::warn!(path = %path.display(), error = %err, "Track scan failed");
                        errors += 1;
                        batch_errors.push((path, err));
                    }
                },
            }
        }

        if let Some(ref mut db) = lib_db
            && !to_cache_indices.is_empty()
        {
            let batch_refs: Vec<(&Track, Option<&[CoverArt]>)> = to_cache_indices
                .iter()
                .map(|(idx, c)| (&tracks[*idx], c.as_deref()))
                .collect();
            if let Err(e) = db.upsert_batch(&batch_refs) {
                tracing::warn!(count = batch_refs.len(), error = %e, "Failed caching scanned tracks to library DB");
            }
        }

        emit(WorkerEvent::ScanBatch {
            tracks,
            scanned,
            total,
            errors: batch_errors,
        });
    }

    if let Some(ref db) = lib_db
        && let Some(ref db_path) = library.db_path
    {
        emit(WorkerEvent::LibraryStatsUpdated {
            stats: db.stats(db_path),
            message: None,
        });
    }

    emit(WorkerEvent::ScanFinished {
        total: scanned,
        errors,
        cancelled: false,
    });
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_save(
    tracks: Vec<Track>,
    options: SaveOptions,
    library_db_path: Option<PathBuf>,
    undo_db_path: Option<PathBuf>,
    undo_mode: SaveUndoMode,
    lib_state: &mut WorkerLibraryState,
    cancel_io: &AtomicBool,
    emit: &impl Fn(WorkerEvent),
) {
    let total = tracks.len();
    let mut saved = 0usize;
    let mut failed = 0usize;
    let mut cancelled = false;
    let update_lib_cache = library_db_path.is_some();
    let db_path_to_open = library_db_path.as_deref().or(undo_db_path.as_deref());
    let mut lib_db = db_path_to_open.and_then(|p| {
        match lib_state.open_or_reuse(p) {
            Ok(db) => Some(db),
            Err(e) => {
                tracing::warn!(db_path = %p.display(), error = %e, "Failed to open library DB during save");
                None
            }
        }
    });

    let before_map: HashMap<u64, (TagData, Option<Vec<CoverArt>>)> = match &undo_mode {
        SaveUndoMode::RecordNew { before, .. } => before
            .iter()
            .map(|(id, tags, covs)| (*id, (tags.clone(), covs.clone())))
            .collect(),
        _ => HashMap::new(),
    };
    let record_new_undo = matches!(undo_mode, SaveUndoMode::RecordNew { .. }) && undo_db_path.is_some();
    let mut undo_items: Vec<UndoTagItemRecord> = Vec::new();

    const SAVE_CHUNK: usize = 4;
    let mut done = 0usize;
    for chunk in tracks.chunks(SAVE_CHUNK) {
        if cancel_io.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        if let Some(first) = chunk.first() {
            emit(WorkerEvent::IoProgress {
                done,
                total,
                current_file: first.file_name.clone(),
                errors: failed,
            });
        }

        // Capture pre-save disk covers only when a cover edit lacks cached pre-edit covers.
        let results: Vec<(usize, Option<Vec<CoverArt>>, Result<(), String>)> = chunk
            .par_iter()
            .enumerate()
            .map(|(i, t)| {
                let mut resolved_before_covs = None;
                if record_new_undo
                    && matches!(t.cover_edit, CoverEdit::Modified(_))
                    && before_map
                        .get(&t.id)
                        .and_then(|(_, covs)| covs.as_ref())
                        .is_none()
                {
                    resolved_before_covs = read_covers_from_disk(&t.path).ok();
                }
                let res = save_track_with_options(t, options.clone());
                (i, resolved_before_covs, res)
            })
            .collect();

        let mut cache_items: Vec<(Track, Option<Vec<CoverArt>>)> = Vec::new();
        for (i, disk_before_covs, res) in results {
            let tr = &chunk[i];
            match res {
                Ok(()) => {
                    saved += 1;
                    let meta = std::fs::metadata(&tr.path).ok();
                    let file_mod_date = meta
                        .as_ref()
                        .map(|m| format_system_time(m.modified()))
                        .unwrap_or_else(|| tr.file_mod_date.clone());
                    let after_mtime_ns = LibraryDb::file_mtime_and_size(&tr.path)
                        .ok()
                        .map(|(m, _)| m);

                    if update_lib_cache && lib_db.is_some() {
                        let covs = match &tr.cover_edit {
                            CoverEdit::Modified(list) => Some(list.clone()),
                            CoverEdit::Unchanged { cover_count: 0 } => Some(Vec::new()),
                            CoverEdit::Unchanged { .. } => None,
                        };
                        cache_items.push((tr.clone(), covs));
                    }

                    if record_new_undo
                        && let Some((before_tags, cached_before_covs)) = before_map.get(&tr.id)
                    {
                        let (before_covers, after_covers) = match &tr.cover_edit {
                            CoverEdit::Modified(after_list) => (
                                cached_before_covs.clone().or(disk_before_covs),
                                Some(after_list.clone()),
                            ),
                            CoverEdit::Unchanged { .. } => (None, None),
                        };
                        undo_items.push(UndoTagItemRecord {
                            path: tr.path.clone(),
                            before_tags: before_tags.clone(),
                            after_tags: tr.current_tags.to_tag_data(),
                            before_covers,
                            after_covers,
                            after_mtime_ns,
                        });
                    } else if let SaveUndoMode::ApplyUndo {
                        step_id,
                        is_redo: true,
                        ..
                    } = undo_mode
                        && let Some(ref db) = lib_db
                    {
                        let _ = db.update_undo_item_after_mtime(step_id, &tr.path, after_mtime_ns);
                    }

                    emit(WorkerEvent::TrackSaved {
                        track_id: tr.id,
                        file_mod_date,
                        tags: tr.current_tags.to_tag_data(),
                        cover_count: tr.cover_edit.cover_count(),
                    });
                }
                Err(error) => {
                    tracing::warn!(track_id = tr.id, path = %tr.path.display(), error = %error, "Track save failed");
                    failed += 1;
                    emit(WorkerEvent::TrackSaveError {
                        track_id: tr.id,
                        error,
                    });
                }
            }
        }
        if update_lib_cache
            && let Some(ref mut db) = lib_db
            && !cache_items.is_empty()
        {
            let refs: Vec<(&Track, Option<&[CoverArt]>)> = cache_items
                .iter()
                .map(|(t, c)| (t, c.as_deref()))
                .collect();
            if let Err(e) = db.upsert_batch(&refs) {
                tracing::warn!(count = refs.len(), error = %e, "Failed caching saved tracks to library DB");
            }
        }

        done = (done + chunk.len()).min(total);
        emit(WorkerEvent::IoProgress {
            done,
            total,
            current_file: chunk
                .last()
                .map(|t| t.file_name.clone())
                .unwrap_or_default(),
            errors: failed,
        });
    }

    let mut undo_labels = None;
    if undo_db_path.is_some()
        && let Some(ref mut db) = lib_db
    {
        match undo_mode {
            SaveUndoMode::RecordNew { label, .. } => {
                if !undo_items.is_empty()
                    && let Err(e) = db.push_undo_step(&label, UndoRecordPayload::Tags(undo_items))
                {
                    tracing::warn!(error = %e, "Failed persisting SQLite undo step for save");
                }
            }
            SaveUndoMode::ApplyUndo { new_cursor_id, .. } => {
                if saved > 0
                    && let Err(e) = db.set_undo_cursor(new_cursor_id)
                {
                    tracing::warn!(error = %e, "Failed updating SQLite undo cursor");
                }
            }
            SaveUndoMode::None => {}
        }
        undo_labels = db.undo_redo_labels().ok();
    }

    emit(WorkerEvent::SaveFinished {
        saved,
        failed,
        cancelled,
        undo_labels,
    });
}

/// Re-reads selected tracks directly from disk while preserving their existing workspace IDs.
pub(super) fn handle_reload_tracks(
    jobs: &[(u64, PathBuf)],
    options: &ReadOptions,
    library: &LibraryScanOptions,
    lib_state: &mut WorkerLibraryState,
    emit: &impl Fn(WorkerEvent),
) {
    let use_db = library.enabled && !options.list_chapters_as_files;
    let mut lib_db = if use_db {
        library.db_path.as_deref().and_then(|p| {
            match lib_state.open_or_reuse(p) {
                Ok(db) => Some(db),
                Err(e) => {
                    tracing::warn!(db_path = %p.display(), error = %e, "Failed to open library DB during track reload");
                    None
                }
            }
        })
    } else {
        None
    };
    let norm_include_dirs = LibraryDb::normalize_include_dirs(&library.include_dirs);
    let has_lib_db = lib_db.is_some();

    type ReloadOutcome = (u64, PathBuf, Result<(Vec<Track>, Option<Vec<CoverArt>>), String>);
    let results: Vec<ReloadOutcome> = jobs
        .par_iter()
        .map(|(track_id, path)| {
            let id_slot = std::sync::atomic::AtomicU64::new(*track_id);
            let alloc = || id_slot.fetch_add(1, Ordering::Relaxed);
            let cache_this =
                has_lib_db && LibraryDb::should_cache_path_normalized(path, &norm_include_dirs);
            let res = read_tracks_with_chapters_and_covers(path, &alloc, options, cache_this);
            (*track_id, path.clone(), res)
        })
        .collect();

    let mut reloaded = Vec::with_capacity(results.len());
    let mut errors = Vec::new();
    let mut to_cache_indices: Vec<(usize, Option<Vec<CoverArt>>)> = Vec::new();

    for (orig_id, path, res) in results {
        match res {
            Ok((mut ts, covs)) => {
                if let Some(mut first) = ts.drain(..).next() {
                    first.id = orig_id;
                    let should_cache = lib_db.is_some()
                        && first.subsong_index.is_none()
                        && LibraryDb::should_cache_path_normalized(&path, &norm_include_dirs);
                    let idx = reloaded.len();
                    reloaded.push(first);
                    if should_cache {
                        to_cache_indices.push((idx, covs));
                    }
                }
            }
            Err(err) => {
                tracing::warn!(track_id = orig_id, path = %path.display(), error = %err, "Track reload from disk failed");
                errors.push((path, err));
            }
        }
    }

    if let Some(ref mut db) = lib_db
        && !to_cache_indices.is_empty()
    {
        let refs: Vec<(&Track, Option<&[CoverArt]>)> = to_cache_indices
            .iter()
            .map(|(idx, c)| (&reloaded[*idx], c.as_deref()))
            .collect();
        if let Err(e) = db.upsert_batch(&refs) {
            tracing::warn!(count = refs.len(), error = %e, "Failed caching reloaded tracks to library DB");
        }
    }

    emit(WorkerEvent::TracksReloaded {
        tracks: reloaded,
        errors,
    });
}

