use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use rayon::prelude::*;
use walkdir::WalkDir;

use crate::core::acoustid::{fetch_gnudb_release, lookup_acoustid, search_gnudb};
use crate::core::actions::{CoverBatchAction, CoverExportOverwrite};
use crate::core::bandcamp::{BandcampSearchOptions, fetch_bandcamp_release, search_bandcamp};
use crate::core::deezer::{fetch_deezer_release, search_deezer};
use crate::core::discogs::{
    DiscogsSearchMode, fetch_discogs_covers, fetch_discogs_release, search_discogs_with_mode,
};
use crate::core::io::{
    ReadOptions, SaveOptions, adjust_cover_image_with_budget, copy_track_to_dir, delete_track_file,
    is_supported_audio, load_cover_from_image_file_typed, move_companion_files_between_dirs,
    move_track_to_dir, optimize_flac_file, prune_empty_parent_dirs, read_covers_from_disk,
    read_tracks_with_chapters, rename_track_file, rename_track_to_path, resolve_cover_import_path,
    save_track_with_options, strip_all_tags_from_path,
};
use crate::core::library_db::{LibraryDb, LibraryStats};
use crate::core::model::{CoverArt, CoverEdit, CoverKind, Track};
use crate::core::musicbrainz::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineProvider,
    fetch_cover_art_with_options, fetch_release_detail, search_releases,
};
use crate::core::pattern::format_track_template;
use crate::core::src_script::{
    SrcScriptDef, fetch_src_release_with_settings, search_src_script_with_settings,
};
use crate::core::websources::{
    ItunesSearchOptions, WebSourceDef, fetch_itunes_release_with_options, fetch_websource_release,
    search_itunes_with_options, search_websource,
};

#[derive(Debug, Clone)]
pub enum CoverModifyOp {
    Append(CoverArt),
    RemoveAt(usize),
    SetKind { cover_idx: usize, kind: CoverKind },
}

#[derive(Debug)]
pub enum WorkerCommand {
    ScanPaths {
        paths: Vec<PathBuf>,
        append: bool,
        recursive: bool,
        options: ReadOptions,
    },
    SaveTracks {
        tracks: Vec<Track>,
        options: SaveOptions,
    },
    RenameTracks {
        jobs: Vec<(u64, PathBuf, String)>,
        prune_empty_dirs: bool,
        move_companion_files: bool,
    },
    RenameDirectories {
        jobs: Vec<(PathBuf, PathBuf)>,
    },
    MoveTracksExact {
        jobs: Vec<(u64, PathBuf, PathBuf)>,
        label: String,
    },
    LoadCovers {
        track_id: u64,
        path: PathBuf,
    },
    RunCoverBatch {
        tracks: Vec<Track>,
        action: CoverBatchAction,
    },
    ModifyCovers {
        tracks: Vec<Track>,
        op: CoverModifyOp,
    },
    StripAllTags {
        jobs: Vec<(u64, PathBuf)>,
    },
    OptimizeFlac {
        paths: Vec<PathBuf>,
    },
    DeleteTracks {
        jobs: Vec<(u64, PathBuf)>,
    },
    CopyOrMoveTracks {
        jobs: Vec<(u64, PathBuf)>,
        dest_dir: PathBuf,
        copy_only: bool,
    },
    SearchOnline {
        provider: OnlineProvider,
        artist: String,
        album: String,
        discogs_mode: DiscogsSearchMode,
        discogs_token: String,
        itunes_opts: ItunesSearchOptions,
        bandcamp_opts: BandcampSearchOptions,
        acoustid_api_key: String,
        sample_path: Option<PathBuf>,
        track_durations_secs: Vec<u64>,
        web_sources: Vec<WebSourceDef>,
        src_scripts: Vec<SrcScriptDef>,
        src_settings: HashMap<String, String>,
    },
    FetchOnlineRelease {
        provider: OnlineProvider,
        id: String,
        fetch_cover: bool,
        mb_cover_resolution: CoverResolution,
        mb_fetch_all_covers: bool,
        discogs_token: String,
        discogs_multi_cover: bool,
        itunes_opts: ItunesSearchOptions,
        bandcamp_opts: BandcampSearchOptions,
        web_sources: Vec<WebSourceDef>,
        src_scripts: Vec<SrcScriptDef>,
        src_settings: HashMap<String, String>,
    },
    LibraryCleanup {
        db_path: PathBuf,
    },
    LibraryClear {
        db_path: PathBuf,
    },
    LibraryRefreshStats {
        db_path: PathBuf,
    },
}

#[derive(Debug)]
pub enum WorkerEvent {
    ScanStarted {
        total_files: usize,
        append: bool,
    },
    ScanBatch {
        tracks: Vec<Track>,
        scanned: usize,
        total: usize,
        errors: Vec<(PathBuf, String)>,
    },
    ScanFinished {
        total: usize,
        errors: usize,
        cancelled: bool,
    },
    SaveProgress {
        done: usize,
        total: usize,
    },
    TrackSaved {
        track_id: u64,
    },
    TrackSaveError {
        track_id: u64,
        error: String,
    },
    SaveFinished {
        saved: usize,
        failed: usize,
    },
    TrackRenamed {
        track_id: u64,
        old_path: PathBuf,
        new_path: PathBuf,
    },
    TrackRenameError {
        track_id: u64,
        error: String,
    },
    RenameFinished {
        renamed: usize,
        failed: usize,
        moves: Vec<(u64, PathBuf, PathBuf)>,
        record_history: bool,
        label: String,
    },
    DirectoryRenamed {
        old_dir: PathBuf,
        new_dir: PathBuf,
    },
    DirectoryRenameFinished {
        renamed: usize,
        failed: usize,
    },
    CoversLoaded {
        track_id: u64,
        covers: Result<Vec<CoverArt>, String>,
    },
    CoverBatchTrackUpdated {
        track_id: u64,
        covers: Vec<CoverArt>,
    },
    CoverBatchFinished {
        processed: usize,
        failed: usize,
        summary: String,
    },
    TagsStripped {
        track_id: u64,
        tag_summary: String,
    },
    StripFinished {
        stripped: usize,
        failed: usize,
    },
    FlacOptimized {
        optimized: usize,
        skipped: usize,
        failed: usize,
    },
    TracksDeleted {
        deleted_ids: Vec<u64>,
        failed: usize,
    },
    TracksCopied {
        copied: usize,
        failed: usize,
        dest_dir: PathBuf,
    },
    OnlineSearchResult(Result<Vec<MbReleaseSummary>, String>),
    OnlineReleaseResult {
        detail: Box<Result<MbReleaseDetail, String>>,
        covers: Option<Result<Vec<CoverArt>, String>>,
    },
    LibraryStatsUpdated {
        stats: LibraryStats,
        message: Option<String>,
    },
}

pub type RepaintCallback = Arc<dyn Fn() + Send + Sync>;

pub struct WorkerHandle {
    cmd_tx: mpsc::Sender<WorkerCommand>,
    event_rx: mpsc::Receiver<WorkerEvent>,
    cancel_scan: Arc<AtomicBool>,
    _join: thread::JoinHandle<()>,
}

impl WorkerHandle {
    pub fn spawn(on_event: RepaintCallback) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCommand>();
        let (event_tx, event_rx) = mpsc::channel::<WorkerEvent>();
        let cancel_scan = Arc::new(AtomicBool::new(false));
        let cancel_clone = Arc::clone(&cancel_scan);
        let next_id = Arc::new(AtomicU64::new(1));

        let join = thread::Builder::new()
            .name("krate-worker".to_string())
            .spawn(move || {
                let emit = |ev: WorkerEvent| {
                    let _ = event_tx.send(ev);
                    on_event();
                };

                let mut active_library_db: Option<PathBuf> = None;

                while let Ok(cmd) = cmd_rx.recv() {
                    match cmd {
                        WorkerCommand::ScanPaths {
                            paths,
                            append,
                            recursive,
                            options,
                        } => {
                            active_library_db = if options.library_enabled {
                                options.library_db_path.clone()
                            } else {
                                None
                            };
                            cancel_clone.store(false, Ordering::Relaxed);
                            handle_scan(&paths, append, recursive, &options, &cancel_clone, &next_id, &emit);
                        }
                        WorkerCommand::SaveTracks { tracks, options } => {
                            if let Some(ref p) = options.library_db_path {
                                active_library_db = Some(p.clone());
                            }
                            handle_save(tracks, options, &emit);
                        }
                        WorkerCommand::RenameTracks {
                            jobs,
                            prune_empty_dirs,
                            move_companion_files,
                        } => {
                            if let Some(ref db_path) = active_library_db
                                && let Ok(db) = LibraryDb::open(db_path)
                            {
                                for (_, old_p, new_name) in &jobs {
                                    let p = Path::new(new_name);
                                    if p.is_absolute() {
                                        db.rename_path(old_p, p);
                                    } else if let Some(parent) = old_p.parent() {
                                        db.rename_path(old_p, &parent.join(new_name));
                                    }
                                }
                            }
                            handle_rename(jobs, prune_empty_dirs, move_companion_files, &emit);
                        }
                        WorkerCommand::RenameDirectories { jobs } => {
                            handle_rename_directories(jobs, &emit);
                        }
                        WorkerCommand::MoveTracksExact { jobs, label } => {
                            if let Some(ref db_path) = active_library_db
                                && let Ok(db) = LibraryDb::open(db_path)
                            {
                                for (_, old_p, new_p) in &jobs {
                                    db.rename_path(old_p, new_p);
                                }
                            }
                            handle_move_exact(jobs, label, &emit);
                        }
                        WorkerCommand::LoadCovers { track_id, path } => {
                            let cached = active_library_db
                                .as_ref()
                                .and_then(|db_path| LibraryDb::open(db_path).ok())
                                .and_then(|db| db.get_covers(&path));
                            let covers = match cached {
                                Some(list) => Ok(list),
                                None => read_covers_from_disk(&path),
                            };
                            emit(WorkerEvent::CoversLoaded { track_id, covers });
                        }
                        WorkerCommand::RunCoverBatch { tracks, action } => {
                            handle_cover_batch(tracks, action, &emit);
                        }
                        WorkerCommand::ModifyCovers { tracks, op } => {
                            handle_modify_covers(tracks, op, &emit);
                        }
                        WorkerCommand::StripAllTags { jobs } => {
                            if let Some(ref db_path) = active_library_db
                                && let Ok(db) = LibraryDb::open(db_path)
                            {
                                for (_, p) in &jobs {
                                    db.remove_path(p);
                                }
                            }
                            handle_strip_tags(jobs, &emit);
                        }
                        WorkerCommand::OptimizeFlac { paths } => {
                            let mut optimized = 0usize;
                            let mut skipped = 0usize;
                            let mut failed = 0usize;
                            for p in paths {
                                match optimize_flac_file(&p, 4096) {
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
                        WorkerCommand::DeleteTracks { jobs } => {
                            if let Some(ref db_path) = active_library_db
                                && let Ok(db) = LibraryDb::open(db_path)
                            {
                                for (_, p) in &jobs {
                                    db.remove_path(p);
                                }
                            }
                            handle_delete_tracks(jobs, &emit);
                        }
                        WorkerCommand::CopyOrMoveTracks {
                            jobs,
                            dest_dir,
                            copy_only,
                        } => {
                            handle_copy_or_move(jobs, dest_dir, copy_only, &emit);
                        }
                        WorkerCommand::SearchOnline {
                            provider,
                            artist,
                            album,
                            discogs_mode,
                            discogs_token,
                            itunes_opts,
                            bandcamp_opts,
                            acoustid_api_key,
                            sample_path,
                            track_durations_secs,
                            web_sources,
                            src_scripts,
                            src_settings,
                        } => {
                            let res = match provider {
                                OnlineProvider::MusicBrainz => search_releases(&artist, &album),
                                OnlineProvider::Discogs => search_discogs_with_mode(
                                    &artist,
                                    &album,
                                    discogs_mode,
                                    &discogs_token,
                                ),
                                OnlineProvider::AppleMusic => search_itunes_with_options(
                                    &artist,
                                    &album,
                                    &ItunesSearchOptions {
                                        apple_music_mode: true,
                                        ..itunes_opts
                                    },
                                ),
                                OnlineProvider::Itunes => {
                                    search_itunes_with_options(&artist, &album, &itunes_opts)
                                }
                                OnlineProvider::Deezer => search_deezer(&artist, &album),
                                OnlineProvider::Bandcamp => {
                                    search_bandcamp(&artist, &album, &bandcamp_opts)
                                }
                                OnlineProvider::AcoustId => match sample_path {
                                    Some(p) => lookup_acoustid(&p, &acoustid_api_key),
                                    None => Err("No local track selected for AcoustID fingerprint.".to_string()),
                                },
                                OnlineProvider::GnuDb => search_gnudb(&track_durations_secs),
                                OnlineProvider::WebSource(ref name) => {
                                    if let Some(def) = web_sources.iter().find(|w| &w.name == name) {
                                        search_websource(def, &artist, &album)
                                    } else {
                                        Err(format!("Web source '{name}' not found."))
                                    }
                                }
                                OnlineProvider::SrcScript(ref name) => {
                                    if let Some(def) = src_scripts.iter().find(|s| &s.name == name) {
                                        let q = format!("{} {}", artist.trim(), album.trim()).trim().to_string();
                                        search_src_script_with_settings(def, &q, &src_settings)
                                    } else {
                                        Err(format!(".src script '{name}' not found."))
                                    }
                                }
                            };
                            emit(WorkerEvent::OnlineSearchResult(res));
                        }
                        WorkerCommand::FetchOnlineRelease {
                            provider,
                            id,
                            fetch_cover,
                            mb_cover_resolution,
                            mb_fetch_all_covers,
                            discogs_token,
                            discogs_multi_cover,
                            itunes_opts,
                            bandcamp_opts,
                            web_sources,
                            src_scripts,
                            src_settings,
                        } => {
                            let (detail, covers) = match provider {
                                OnlineProvider::MusicBrainz | OnlineProvider::AcoustId => {
                                    let d = fetch_release_detail(&id);
                                    let c = if fetch_cover && d.is_ok() {
                                        Some(fetch_cover_art_with_options(
                                            &id,
                                            mb_cover_resolution,
                                            mb_fetch_all_covers,
                                        ))
                                    } else {
                                        None
                                    };
                                    (d, c)
                                }
                                OnlineProvider::Discogs => {
                                    let d = fetch_discogs_release(&id, &discogs_token);
                                    let max_imgs = if discogs_multi_cover { 5 } else { 1 };
                                    let c = if fetch_cover && d.is_ok() {
                                        Some(fetch_discogs_covers(&id, &discogs_token, max_imgs))
                                    } else {
                                        None
                                    };
                                    (d, c)
                                }
                                OnlineProvider::AppleMusic => {
                                    let (d, c_opt) = fetch_itunes_release_with_options(
                                        &id,
                                        fetch_cover,
                                        &ItunesSearchOptions {
                                            apple_music_mode: true,
                                            ..itunes_opts
                                        },
                                    );
                                    (d, c_opt.map(|r| r.map(|art| vec![art])))
                                }
                                OnlineProvider::Itunes => {
                                    let (d, c_opt) = fetch_itunes_release_with_options(
                                        &id,
                                        fetch_cover,
                                        &itunes_opts,
                                    );
                                    (d, c_opt.map(|r| r.map(|art| vec![art])))
                                }
                                OnlineProvider::Deezer => {
                                    let (d, c_opt) = fetch_deezer_release(&id, fetch_cover);
                                    (d, c_opt.map(|r| r.map(|art| vec![art])))
                                }
                                OnlineProvider::Bandcamp => {
                                    let (d, c_opt) =
                                        fetch_bandcamp_release(&id, fetch_cover, &bandcamp_opts);
                                    (d, c_opt.map(|r| r.map(|art| vec![art])))
                                }
                                OnlineProvider::GnuDb => (fetch_gnudb_release(&id), None),
                                OnlineProvider::WebSource(ref name) => {
                                    if let Some(def) = web_sources.iter().find(|w| &w.name == name) {
                                        let (d, c_opt) =
                                            fetch_websource_release(def, &id, fetch_cover);
                                        (d, c_opt.map(|r| r.map(|art| vec![art])))
                                    } else {
                                        (Err(format!("Web source '{name}' not found.")), None)
                                    }
                                }
                                OnlineProvider::SrcScript(ref name) => {
                                    if let Some(def) = src_scripts.iter().find(|s| &s.name == name) {
                                        let (d, c_opt) = fetch_src_release_with_settings(
                                            def,
                                            &id,
                                            fetch_cover,
                                            &src_settings,
                                        );
                                        (d, c_opt.map(|r| r.map(|art| vec![art])))
                                    } else {
                                        (Err(format!(".src script '{name}' not found.")), None)
                                    }
                                }
                            };
                            emit(WorkerEvent::OnlineReleaseResult {
                                detail: Box::new(detail),
                                covers,
                            });
                        }
                        WorkerCommand::LibraryCleanup { db_path } => {
                            active_library_db = Some(db_path.clone());
                            match LibraryDb::open(&db_path) {
                                Ok(db) => match db.cleanup_missing() {
                                    Ok((rf, rc)) => {
                                        let stats = db.stats(&db_path);
                                        emit(WorkerEvent::LibraryStatsUpdated {
                                            stats,
                                            message: Some(format!(
                                                "Library cleanup removed {rf} missing file(s) and {rc} orphaned cover(s)."
                                            )),
                                        });
                                    }
                                    Err(e) => emit(WorkerEvent::LibraryStatsUpdated {
                                        stats: LibraryStats::default(),
                                        message: Some(e),
                                    }),
                                },
                                Err(e) => emit(WorkerEvent::LibraryStatsUpdated {
                                    stats: LibraryStats::default(),
                                    message: Some(e),
                                }),
                            }
                        }
                        WorkerCommand::LibraryClear { db_path } => {
                            active_library_db = Some(db_path.clone());
                            match LibraryDb::open(&db_path) {
                                Ok(db) => match db.clear() {
                                    Ok(()) => {
                                        let stats = db.stats(&db_path);
                                        emit(WorkerEvent::LibraryStatsUpdated {
                                            stats,
                                            message: Some("Library database cleared.".to_string()),
                                        });
                                    }
                                    Err(e) => emit(WorkerEvent::LibraryStatsUpdated {
                                        stats: LibraryStats::default(),
                                        message: Some(e),
                                    }),
                                },
                                Err(e) => emit(WorkerEvent::LibraryStatsUpdated {
                                    stats: LibraryStats::default(),
                                    message: Some(e),
                                }),
                            }
                        }
                        WorkerCommand::LibraryRefreshStats { db_path } => {
                            active_library_db = Some(db_path.clone());
                            if let Ok(db) = LibraryDb::open(&db_path) {
                                emit(WorkerEvent::LibraryStatsUpdated {
                                    stats: db.stats(&db_path),
                                    message: None,
                                });
                            }
                        }
                    }
                }
            })
            .expect("Failed to spawn worker thread");

        Self {
            cmd_tx,
            event_rx,
            cancel_scan,
            _join: join,
        }
    }

    pub fn send(&self, cmd: WorkerCommand) {
        if matches!(cmd, WorkerCommand::ScanPaths { .. }) {
            self.cancel_scan.store(true, Ordering::Relaxed);
        }
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn cancel_current_scan(&self) {
        self.cancel_scan.store(true, Ordering::Relaxed);
    }

    pub fn try_recv(&self) -> Option<WorkerEvent> {
        self.event_rx.try_recv().ok()
    }
}

fn collect_audio_files(paths: &[PathBuf], recursive: bool, cancel: &AtomicBool) -> Vec<PathBuf> {
    let mut files = Vec::new();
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
                .flatten()
            {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let p = entry.path();
                if p.is_file() && is_supported_audio(p) {
                    files.push(p.to_path_buf());
                }
            }
        }
    }
    files
}

fn handle_scan(
    paths: &[PathBuf],
    append: bool,
    recursive: bool,
    options: &ReadOptions,
    cancel: &AtomicBool,
    next_id: &AtomicU64,
    emit: &impl Fn(WorkerEvent),
) {
    let files = collect_audio_files(paths, recursive, cancel);
    let total = files.len();
    emit(WorkerEvent::ScanStarted {
        total_files: total,
        append,
    });

    if cancel.load(Ordering::Relaxed) {
        emit(WorkerEvent::ScanFinished {
            total: 0,
            errors: 0,
            cancelled: true,
        });
        return;
    }

    let use_db = options.library_enabled && !options.list_chapters_as_files;
    let mut lib_db = if use_db {
        options
            .library_db_path
            .as_deref()
            .and_then(|p| LibraryDb::open(p).ok())
    } else {
        None
    };

    let mut scanned = 0usize;
    let mut errors = 0usize;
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
                && LibraryDb::should_cache_path(path, &options.library_include_dirs)
            {
                let id = next_id.fetch_add(1, Ordering::Relaxed);
                if let Some(cached_track) = db.get_if_fresh(path, id) {
                    scanned += 1;
                    tracks.push(cached_track);
                    continue;
                }
            }
            misses.push(path.clone());
        }

        let has_lib_db = lib_db.is_some();
        let results: Vec<(PathBuf, Result<(Vec<Track>, Option<Vec<CoverArt>>), String>)> = misses
            .par_iter()
            .map(|path| {
                let alloc = || next_id.fetch_add(1, Ordering::Relaxed);
                let cache_this = has_lib_db
                    && LibraryDb::should_cache_path(path, &options.library_include_dirs);
                match read_tracks_with_chapters(path, &alloc, options) {
                    Ok(ts) => {
                        let covs = if cache_this
                            && ts.len() == 1
                            && ts[0].subsong_index.is_none()
                            && ts[0].original_cover_count > 0
                        {
                            read_covers_from_disk(path).ok()
                        } else {
                            None
                        };
                        (path.clone(), Ok((ts, covs)))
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
                        && LibraryDb::should_cache_path(&path, &options.library_include_dirs)
                    {
                        to_cache.push((ts[0].clone(), covs));
                    }
                    tracks.extend(ts);
                }
                Err(err) => {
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
            let _ = db.upsert_batch(&batch_refs);
        }

        emit(WorkerEvent::ScanBatch {
            tracks,
            scanned,
            total,
            errors: batch_errors,
        });
    }

    if let Some(ref db) = lib_db
        && let Some(ref db_path) = options.library_db_path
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

fn handle_save(tracks: Vec<Track>, options: SaveOptions, emit: &impl Fn(WorkerEvent)) {
    let total = tracks.len();
    let mut saved = 0usize;
    let mut failed = 0usize;
    let mut lib_db = options
        .library_db_path
        .as_deref()
        .and_then(|p| LibraryDb::open(p).ok());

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
            let _ = db.upsert_batch(&refs);
        }

        let done = ((idx + 1) * 32).min(total);
        emit(WorkerEvent::SaveProgress { done, total });
    }

    emit(WorkerEvent::SaveFinished { saved, failed });
}

fn handle_rename(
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

fn handle_rename_directories(jobs: Vec<(PathBuf, PathBuf)>, emit: &impl Fn(WorkerEvent)) {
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

fn handle_move_exact(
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

fn next_non_colliding_cover_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("cover");
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("jpg");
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

fn handle_cover_batch(tracks: Vec<Track>, action: CoverBatchAction, emit: &impl Fn(WorkerEvent)) {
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
                            match &tr.cover_edit {
                                CoverEdit::Modified(list) => list.clone(),
                                CoverEdit::Unchanged { .. } => {
                                    read_covers_from_disk(&tr.path).unwrap_or_default()
                                }
                            }
                        };
                        existing.retain(|c| c.pic_type != pic_type);
                        existing.push(art);
                        existing.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
                        processed += 1;
                        emit(WorkerEvent::CoverBatchTrackUpdated {
                            track_id: tr.id,
                            covers: existing,
                        });
                    }
                    Err(_) => failed += 1,
                }
            }
            emit(WorkerEvent::CoverBatchFinished {
                processed,
                failed,
                summary: format!("Imported cover art on {processed} track(s) ({failed} skipped)."),
            });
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
                let covers: Vec<CoverArt> = match &tr.cover_edit {
                    CoverEdit::Modified(list) => list.clone(),
                    CoverEdit::Unchanged { .. } => {
                        read_covers_from_disk(&tr.path).unwrap_or_default()
                    }
                }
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
            emit(WorkerEvent::CoverBatchFinished {
                processed,
                failed,
                summary: format!("Exported cover art for {processed} track(s) ({failed} skipped)."),
            });
        }
        CoverBatchAction::AdjustCover {
            max_dim,
            target_format,
            quality,
            max_size_kb,
            filter_kind,
        } => {
            for tr in &tracks {
                let covers = match &tr.cover_edit {
                    CoverEdit::Modified(list) => list.clone(),
                    CoverEdit::Unchanged { .. } => {
                        read_covers_from_disk(&tr.path).unwrap_or_default()
                    }
                };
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
                    emit(WorkerEvent::CoverBatchTrackUpdated {
                        track_id: tr.id,
                        covers: adjusted,
                    });
                }
            }
            emit(WorkerEvent::CoverBatchFinished {
                processed,
                failed,
                summary: format!(
                    "Adjusted cover art on {processed} track(s) (Ctrl+S to save; {failed} failed)."
                ),
            });
        }
        CoverBatchAction::SetCoverProperties {
            pic_type,
            description,
            update_type,
            filter_kind,
        } => {
            for (idx, tr) in tracks.iter().enumerate() {
                let mut covers = match &tr.cover_edit {
                    CoverEdit::Modified(list) => list.clone(),
                    CoverEdit::Unchanged { .. } => {
                        read_covers_from_disk(&tr.path).unwrap_or_default()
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
                    emit(WorkerEvent::CoverBatchTrackUpdated {
                        track_id: tr.id,
                        covers,
                    });
                }
            }
            emit(WorkerEvent::CoverBatchFinished {
                processed,
                failed,
                summary: format!("Updated cover properties on {processed} track(s) (Ctrl+S to save)."),
            });
        }
    }
}

fn handle_modify_covers(
    tracks: Vec<Track>,
    op: CoverModifyOp,
    emit: &impl Fn(WorkerEvent),
) {
    let mut processed = 0usize;
    let mut failed = 0usize;
    for tr in &tracks {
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
        match &op {
            CoverModifyOp::Append(art) => {
                covers.push(art.clone());
            }
            CoverModifyOp::RemoveAt(idx) => {
                if covers.len() > 1 && *idx < covers.len() {
                    covers.remove(*idx);
                } else {
                    covers.clear();
                }
            }
            CoverModifyOp::SetKind { cover_idx, kind } => {
                if let Some(art) = covers.get_mut(*cover_idx) {
                    art.pic_type = *kind;
                } else {
                    continue;
                }
            }
        }
        processed += 1;
        emit(WorkerEvent::CoverBatchTrackUpdated {
            track_id: tr.id,
            covers,
        });
    }
    let summary = match op {
        CoverModifyOp::Append(_) => format!("Added cover art on {processed} track(s) (Ctrl+S to save)"),
        CoverModifyOp::RemoveAt(_) => format!("Removed cover art on {processed} track(s) (Ctrl+S to save)"),
        CoverModifyOp::SetKind { .. } => format!("Updated cover type on {processed} track(s) (Ctrl+S to save)"),
    };
    emit(WorkerEvent::CoverBatchFinished {
        processed,
        failed,
        summary,
    });
}

fn handle_strip_tags(jobs: Vec<(u64, PathBuf)>, emit: &impl Fn(WorkerEvent)) {
    let mut stripped = 0usize;
    let mut failed = 0usize;
    for (track_id, path) in jobs {
        match strip_all_tags_from_path(&path) {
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

fn handle_delete_tracks(jobs: Vec<(u64, PathBuf)>, emit: &impl Fn(WorkerEvent)) {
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

fn handle_copy_or_move(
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
