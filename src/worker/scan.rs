use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rayon::prelude::*;
use walkdir::WalkDir;

use crate::core::io::{
    ReadOptions, SaveOptions, is_supported_audio, read_tracks_with_chapters_and_covers,
    save_track_with_options,
};
use crate::core::library_db::{CachedFileRow, LibraryDb, normalize_path_key};
use crate::core::model::{CoverArt, CoverEdit, Track};

use super::library::WorkerLibraryState;
use super::{LibraryScanOptions, WorkerEvent};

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
            let max_depth = if recursive { usize::MAX } else { 1 };
            for entry in WalkDir::new(root)
                .max_depth(max_depth)
                .follow_links(false)
                .into_iter()
            {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                match entry {
                    Ok(ent) => {
                        let p = ent.path();
                        if p.is_file() && is_supported_audio(p) {
                            files.push(p.to_path_buf());
                        }
                    }
                    Err(e) => {
                        let err_path = e
                            .path()
                            .map(PathBuf::from)
                            .unwrap_or_else(|| root.clone());
                        tracing::warn!(path = %err_path.display(), error = %e, "Directory walk error during scan");
                        walk_errors.push((err_path, format!("Directory traversal error: {e}")));
                    }
                }
            }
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

        let mut tracks = Vec::with_capacity(chunk.len());
        let mut misses: Vec<PathBuf> = Vec::with_capacity(chunk.len());

        for path in chunk {
            if let Some(ref db) = lib_db
                && LibraryDb::should_cache_path_normalized(path, &norm_include_dirs)
                && let Ok((mtime_ns, file_size)) = LibraryDb::file_mtime_and_size(path)
            {
                let parent = path.parent().map(PathBuf::from).unwrap_or_default();
                let dir_map = dir_caches
                    .entry(parent.clone())
                    .or_insert_with(|| db.load_dir_cache(&parent));
                let norm_key = normalize_path_key(path);
                if let Some(row) = dir_map.get(&norm_key) {
                    let id = next_id.fetch_add(1, Ordering::Relaxed);
                    if let Some(cached_track) =
                        LibraryDb::track_from_cached_row(row, path, mtime_ns, file_size, id)
                    {
                        scanned += 1;
                        tracks.push(cached_track);
                        continue;
                    }
                }
            }
            misses.push(path.clone());
        }

        let has_lib_db = lib_db.is_some();
        type ScanMissResult = (PathBuf, Result<(Vec<Track>, Option<Vec<CoverArt>>), String>);
        let results: Vec<ScanMissResult> = misses
            .par_iter()
            .map(|path| {
                let alloc = || next_id.fetch_add(1, Ordering::Relaxed);
                let cache_this = has_lib_db
                    && LibraryDb::should_cache_path_normalized(path, &norm_include_dirs);
                match read_tracks_with_chapters_and_covers(path, &alloc, options, cache_this) {
                    Ok((ts, covs)) => {
                        let keep_covs = if cache_this && ts.len() == 1 && ts[0].subsong_index.is_none() {
                            covs
                        } else {
                            None
                        };
                        (path.clone(), Ok((ts, keep_covs)))
                    }
                    Err(e) => (path.clone(), Err(e)),
                }
            })
            .collect();

        let mut batch_errors = Vec::new();
        let mut to_cache: Vec<(Track, Option<Vec<CoverArt>>)> = Vec::new();
        for (path, res) in results {
            scanned += 1;
            match res {
                Ok((ts, covs)) => {
                    if lib_db.is_some()
                        && ts.len() == 1
                        && ts[0].subsong_index.is_none()
                        && LibraryDb::should_cache_path_normalized(&path, &norm_include_dirs)
                    {
                        to_cache.push((ts[0].clone(), covs));
                    }
                    tracks.extend(ts);
                }
                Err(err) => {
                    tracing::warn!(path = %path.display(), error = %err, "Track scan failed");
                    errors += 1;
                    batch_errors.push((path, err));
                }
            }
        }

        if let Some(ref mut db) = lib_db
            && !to_cache.is_empty()
        {
            let batch_refs: Vec<(&Track, Option<&[CoverArt]>)> = to_cache
                .iter()
                .map(|(t, c)| (t, c.as_deref()))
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

pub(super) fn handle_save(
    tracks: Vec<Track>,
    options: SaveOptions,
    library_db_path: Option<PathBuf>,
    lib_state: &mut WorkerLibraryState,
    emit: &impl Fn(WorkerEvent),
) {
    let total = tracks.len();
    let mut saved = 0usize;
    let mut failed = 0usize;
    let mut lib_db = library_db_path.as_deref().and_then(|p| {
        match lib_state.open_or_reuse(p) {
            Ok(db) => Some(db),
            Err(e) => {
                tracing::warn!(db_path = %p.display(), error = %e, "Failed to open library DB during save");
                None
            }
        }
    });

    for (idx, chunk) in tracks.chunks(32).enumerate() {
        let results: Vec<(usize, Result<(), String>)> = chunk
            .par_iter()
            .enumerate()
            .map(|(i, t)| (i, save_track_with_options(t, options.clone())))
            .collect();

        let mut cache_items: Vec<(Track, Option<Vec<CoverArt>>)> = Vec::new();
        for (i, res) in results {
            let tr = &chunk[i];
            match res {
                Ok(()) => {
                    saved += 1;
                    if lib_db.is_some() {
                        let covs = match &tr.cover_edit {
                            CoverEdit::Modified(list) => Some(list.clone()),
                            CoverEdit::Unchanged { cover_count: 0 } => Some(Vec::new()),
                            CoverEdit::Unchanged { .. } => None,
                        };
                        cache_items.push((tr.clone(), covs));
                    }
                    emit(WorkerEvent::TrackSaved { track_id: tr.id });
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
        if let Some(ref mut db) = lib_db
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

        let done = ((idx + 1) * 32).min(total);
        emit(WorkerEvent::SaveProgress { done, total });
    }

    emit(WorkerEvent::SaveFinished { saved, failed });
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
    let mut to_cache: Vec<(Track, Option<Vec<CoverArt>>)> = Vec::new();

    for (orig_id, path, res) in results {
        match res {
            Ok((mut ts, covs)) => {
                if let Some(mut first) = ts.drain(..).next() {
                    first.id = orig_id;
                    if lib_db.is_some()
                        && first.subsong_index.is_none()
                        && LibraryDb::should_cache_path_normalized(&path, &norm_include_dirs)
                    {
                        to_cache.push((first.clone(), covs));
                    }
                    reloaded.push(first);
                }
            }
            Err(err) => {
                tracing::warn!(track_id = orig_id, path = %path.display(), error = %err, "Track reload from disk failed");
                errors.push((path, err));
            }
        }
    }

    if let Some(ref mut db) = lib_db
        && !to_cache.is_empty()
    {
        let refs: Vec<(&Track, Option<&[CoverArt]>)> = to_cache
            .iter()
            .map(|(t, c)| (t, c.as_deref()))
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

