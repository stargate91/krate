mod fs_tasks;
mod library;
mod scan;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use crate::core::actions::CoverBatchAction;
pub use crate::core::actions::CoverModifyOp;
use crate::core::actions::{run_cover_batch, run_cover_modify};
use crate::core::bandcamp::BandcampSearchOptions;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::io::{ReadOptions, SaveOptions};
use crate::core::itunes::ItunesSearchOptions;
use crate::core::library_db::LibraryStats;
use crate::core::model::{CoverArt, TagData, Track};
use crate::core::online_cache::{
    execute_online_release_fetch_cached, execute_online_search_cached,
};
use crate::core::online_dispatch::{OnlineReleaseFetchRequest, OnlineSearchRequest};
use crate::core::online_types::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineProvider,
};
use crate::core::websources::WebSourceDef;

use fs_tasks::{
    handle_copy_or_move, handle_delete_tracks, handle_move_exact, handle_optimize_flac,
    handle_rename, handle_rename_directories, handle_strip_tags,
};
use library::WorkerLibraryState;
use scan::{handle_reload_tracks, handle_save, handle_scan};

#[derive(Debug, Clone, Default)]
pub struct LibraryScanOptions {
    pub enabled: bool,
    pub include_dirs: Vec<PathBuf>,
    pub db_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub enum SaveUndoMode {
    #[default]
    None,
    RecordNew {
        label: String,
        /// `(track_id, before_tags, before_covers_if_cached)`
        before: Vec<(u64, TagData, Option<Vec<CoverArt>>)>,
    },
    ApplyUndo {
        step_id: i64,
        new_cursor_id: i64,
        is_redo: bool,
    },
}

#[derive(Debug, Clone, Default)]
pub enum RenameUndoMode {
    #[default]
    None,
    RecordNew {
        label: String,
    },
    ApplyUndo {
        new_cursor_id: i64,
    },
}

#[derive(Debug, Clone)]
pub struct StripUndoJob {
    pub track_id: u64,
    pub path: PathBuf,
    pub before_tags: TagData,
    pub before_covers: Option<Vec<CoverArt>>,
}

#[derive(Debug)]
pub enum WorkerCommand {
    ScanPaths {
        paths: Vec<PathBuf>,
        append: bool,
        recursive: bool,
        options: ReadOptions,
        library: LibraryScanOptions,
    },
    ReloadSelectedTracks {
        jobs: Vec<(u64, PathBuf)>,
        options: ReadOptions,
        library: LibraryScanOptions,
    },
    SaveTracks {
        tracks: Vec<Track>,
        options: SaveOptions,
        library_db_path: Option<PathBuf>,
        undo_db_path: Option<PathBuf>,
        undo_mode: SaveUndoMode,
    },
    RenameTracks {
        jobs: Vec<(u64, PathBuf, String)>,
        prune_empty_dirs: bool,
        move_companion_files: bool,
        undo_db_path: Option<PathBuf>,
        label: String,
    },
    RenameDirectories {
        jobs: Vec<(PathBuf, PathBuf)>,
    },
    MoveTracksExact {
        jobs: Vec<(u64, PathBuf, PathBuf)>,
        label: String,
        undo_db_path: Option<PathBuf>,
        undo_mode: RenameUndoMode,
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
        jobs: Vec<StripUndoJob>,
        undo_db_path: Option<PathBuf>,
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
        itunes_opts: ItunesSearchOptions,
        bandcamp_opts: BandcampSearchOptions,
        sample_path: Option<PathBuf>,
        track_durations_secs: Vec<u64>,
        web_sources: Vec<WebSourceDef>,
        cache_db_path: Option<PathBuf>,
    },
    FetchOnlineRelease {
        provider: OnlineProvider,
        id: String,
        fetch_cover: bool,
        mb_cover_resolution: CoverResolution,
        mb_fetch_all_covers: bool,
        discogs_multi_cover: bool,
        itunes_opts: ItunesSearchOptions,
        bandcamp_opts: BandcampSearchOptions,
        web_sources: Vec<WebSourceDef>,
        cache_db_path: Option<PathBuf>,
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
    SyncTagDrafts {
        db_path: PathBuf,
        dirty: Vec<(PathBuf, TagData, Option<Vec<CoverArt>>)>,
        clean_paths: Vec<PathBuf>,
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
    TracksReloaded {
        tracks: Vec<Track>,
        errors: Vec<(PathBuf, String)>,
    },
    IoProgress {
        done: usize,
        total: usize,
        current_file: String,
        errors: usize,
    },
    TrackSaved {
        track_id: u64,
        file_mod_date: String,
        tags: TagData,
        cover_count: usize,
    },
    TrackSaveError {
        track_id: u64,
        error: String,
    },
    SaveFinished {
        saved: usize,
        failed: usize,
        cancelled: bool,
        undo_labels: Option<(Option<String>, Option<String>)>,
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
        cancelled: bool,
        label: String,
        undo_labels: Option<(Option<String>, Option<String>)>,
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
        first_thumb: Option<crate::core::model::DecodedThumb>,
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
        file_mod_date: String,
    },
    StripFinished {
        stripped: usize,
        failed: usize,
        cancelled: bool,
        undo_labels: Option<(Option<String>, Option<String>)>,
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
    fast_tx: mpsc::Sender<WorkerCommand>,
    event_rx: mpsc::Receiver<WorkerEvent>,
    cancel_scan: Arc<AtomicBool>,
    cancel_io: Arc<AtomicBool>,
    _join: thread::JoinHandle<()>,
    _fast_join: thread::JoinHandle<()>,
}

impl WorkerHandle {
    pub fn spawn(on_event: RepaintCallback) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCommand>();
        let (fast_tx, fast_rx) = mpsc::channel::<WorkerCommand>();
        let (event_tx, event_rx) = mpsc::channel::<WorkerEvent>();
        let cancel_scan = Arc::new(AtomicBool::new(false));
        let cancel_clone = Arc::clone(&cancel_scan);
        let cancel_io = Arc::new(AtomicBool::new(false));
        let cancel_io_clone = Arc::clone(&cancel_io);
        let next_id = Arc::new(AtomicU64::new(1));
        let shared_db_path: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));

        let shared_heavy = Arc::clone(&shared_db_path);
        let event_tx_heavy = event_tx.clone();
        let on_event_heavy = Arc::clone(&on_event);
        let join = thread::Builder::new()
            .name("krate-worker".to_string())
            .spawn(move || {
                let emit = |ev: WorkerEvent| {
                    if let Err(e) = event_tx_heavy.send(ev) {
                        tracing::error!(error = %e, "Worker failed sending event to dropped UI channel");
                    }
                    on_event_heavy();
                };
                let mut lib_state = WorkerLibraryState::with_shared(shared_heavy);

                while let Ok(cmd) = cmd_rx.recv() {
                    dispatch_command(
                        cmd,
                        &mut lib_state,
                        &cancel_clone,
                        &cancel_io_clone,
                        &next_id,
                        &emit,
                    );
                }
            })
            .expect("Failed to spawn worker thread");

        let fast_join = thread::Builder::new()
            .name("krate-fast-worker".to_string())
            .spawn(move || {
                let emit = |ev: WorkerEvent| {
                    if let Err(e) = event_tx.send(ev) {
                        tracing::error!(error = %e, "Fast worker failed sending event to dropped UI channel");
                    }
                    on_event();
                };
                let mut fast_lib = WorkerLibraryState::default();
                let dummy_cancel = AtomicBool::new(false);
                let dummy_cancel_io = AtomicBool::new(false);
                let dummy_id = AtomicU64::new(0);

                while let Ok(cmd) = fast_rx.recv() {
                    match shared_db_path.lock() {
                        Ok(guard) => fast_lib.active_db = guard.clone(),
                        Err(e) => {
                            tracing::error!(error = %e, "shared_db_path mutex poisoned in fast worker");
                        }
                    }
                    dispatch_command(
                        cmd,
                        &mut fast_lib,
                        &dummy_cancel,
                        &dummy_cancel_io,
                        &dummy_id,
                        &emit,
                    );
                }
            })
            .expect("Failed to spawn fast worker thread");

        Self {
            cmd_tx,
            fast_tx,
            event_rx,
            cancel_scan,
            cancel_io,
            _join: join,
            _fast_join: fast_join,
        }
    }

    pub fn send(&self, cmd: WorkerCommand) {
        if matches!(cmd, WorkerCommand::ScanPaths { .. }) {
            self.cancel_scan.store(true, Ordering::Relaxed);
        }
        if matches!(
            cmd,
            WorkerCommand::SaveTracks { .. }
                | WorkerCommand::RenameTracks { .. }
                | WorkerCommand::RenameDirectories { .. }
                | WorkerCommand::MoveTracksExact { .. }
                | WorkerCommand::StripAllTags { .. }
                | WorkerCommand::OptimizeFlac { .. }
                | WorkerCommand::DeleteTracks { .. }
                | WorkerCommand::CopyOrMoveTracks { .. }
        ) {
            self.cancel_io.store(false, Ordering::Relaxed);
        }
        if matches!(
            cmd,
            WorkerCommand::LoadCovers { .. }
                | WorkerCommand::SearchOnline { .. }
                | WorkerCommand::FetchOnlineRelease { .. }
                | WorkerCommand::SyncTagDrafts { .. }
        ) {
            if let Err(e) = self.fast_tx.send(cmd) {
                tracing::error!(error = %e, "Failed to dispatch command to fast worker thread");
            }
        } else if let Err(e) = self.cmd_tx.send(cmd) {
            tracing::error!(error = %e, "Failed to dispatch command to worker thread");
        }
    }

    pub fn cancel_current_scan(&self) {
        self.cancel_scan.store(true, Ordering::Relaxed);
    }

    pub fn cancel_current_io(&self) {
        self.cancel_io.store(true, Ordering::Relaxed);
    }

    pub fn poll_event(&self) -> Result<Option<WorkerEvent>, mpsc::TryRecvError> {
        match self.event_rx.try_recv() {
            Ok(ev) => Ok(Some(ev)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(e @ mpsc::TryRecvError::Disconnected) => Err(e),
        }
    }
}

fn dispatch_command(
    cmd: WorkerCommand,
    lib_state: &mut WorkerLibraryState,
    cancel_scan: &AtomicBool,
    cancel_io: &AtomicBool,
    next_id: &AtomicU64,
    emit: &impl Fn(WorkerEvent),
) {
    match cmd {
        WorkerCommand::ScanPaths {
            paths,
            append,
            recursive,
            options,
            library,
        } => {
            lib_state.set_from_scan(library.enabled, &library.db_path);
            cancel_scan.store(false, Ordering::Relaxed);
            handle_scan(
                &paths,
                append,
                recursive,
                &options,
                &library,
                lib_state,
                cancel_scan,
                next_id,
                emit,
            );
        }
        WorkerCommand::ReloadSelectedTracks {
            jobs,
            options,
            library,
        } => {
            lib_state.set_from_scan(library.enabled, &library.db_path);
            handle_reload_tracks(&jobs, &options, &library, lib_state, emit);
        }
        WorkerCommand::SaveTracks {
            tracks,
            options,
            library_db_path,
            undo_db_path,
            undo_mode,
        } => {
            lib_state.set_if_present(&library_db_path);
            handle_save(
                tracks,
                options,
                library_db_path,
                undo_db_path,
                undo_mode,
                lib_state,
                cancel_io,
                emit,
            );
        }
        WorkerCommand::RenameTracks {
            jobs,
            prune_empty_dirs,
            move_companion_files,
            undo_db_path,
            label,
        } => {
            let moves = handle_rename(
                jobs,
                prune_empty_dirs,
                move_companion_files,
                undo_db_path,
                label,
                lib_state,
                cancel_io,
                emit,
            );
            lib_state.sync_exact_moves(&moves);
        }
        WorkerCommand::RenameDirectories { jobs } => {
            let moves = handle_rename_directories(jobs, cancel_io, emit);
            lib_state.sync_dir_renames(&moves);
        }
        WorkerCommand::MoveTracksExact {
            jobs,
            label,
            undo_db_path,
            undo_mode,
        } => {
            let moves = handle_move_exact(
                jobs,
                label,
                undo_db_path,
                undo_mode,
                lib_state,
                cancel_io,
                emit,
            );
            lib_state.sync_exact_moves(&moves);
        }
        WorkerCommand::LoadCovers { track_id, path } => {
            let (covers, first_thumb) = match lib_state.load_covers_with_thumb(&path) {
                Ok((list, thumb)) => (Ok(list), thumb),
                Err(e) => {
                    tracing::warn!(track_id, path = %path.display(), error = %e, "Failed loading covers");
                    (Err(e), None)
                }
            };
            emit(WorkerEvent::CoversLoaded {
                track_id,
                covers,
                first_thumb,
            });
        }
        WorkerCommand::RunCoverBatch { tracks, action } => {
            let res = run_cover_batch(&tracks, action, &mut |track_id, covers| {
                emit(WorkerEvent::CoverBatchTrackUpdated { track_id, covers });
            });
            emit(WorkerEvent::CoverBatchFinished {
                processed: res.processed,
                failed: res.failed,
                summary: res.summary,
            });
        }
        WorkerCommand::ModifyCovers { tracks, op } => {
            let res = run_cover_modify(&tracks, &op, &mut |track_id, covers| {
                emit(WorkerEvent::CoverBatchTrackUpdated { track_id, covers });
            });
            emit(WorkerEvent::CoverBatchFinished {
                processed: res.processed,
                failed: res.failed,
                summary: res.summary,
            });
        }
        WorkerCommand::StripAllTags { jobs, undo_db_path } => {
            let removed = handle_strip_tags(jobs, undo_db_path, lib_state, cancel_io, emit);
            lib_state.sync_removals(&removed);
        }
        WorkerCommand::OptimizeFlac { paths } => {
            handle_optimize_flac(paths, cancel_io, emit);
        }
        WorkerCommand::DeleteTracks { jobs } => {
            let removed = handle_delete_tracks(jobs, cancel_io, emit);
            lib_state.sync_removals(&removed);
        }
        WorkerCommand::CopyOrMoveTracks {
            jobs,
            dest_dir,
            copy_only,
        } => {
            let moves = handle_copy_or_move(jobs, dest_dir, copy_only, cancel_io, emit);
            lib_state.sync_exact_moves(&moves);
        }
        WorkerCommand::SearchOnline {
            provider,
            artist,
            album,
            discogs_mode,
            itunes_opts,
            bandcamp_opts,
            sample_path,
            track_durations_secs,
            web_sources,
            cache_db_path,
        } => {
            let req = OnlineSearchRequest {
                provider,
                artist,
                album,
                discogs_mode,
                itunes_opts,
                bandcamp_opts,
                sample_path,
                track_durations_secs,
                web_sources,
            };
            lib_state.set_if_present(&cache_db_path);
            let db = lib_state.active_db_mut();
            let res = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                execute_online_search_cached(&req, db)
            })) {
                Ok(r) => r,
                Err(_) => Err("Internal panic during online search (see logs).".to_string()),
            };
            emit(WorkerEvent::OnlineSearchResult(res));
        }
        WorkerCommand::FetchOnlineRelease {
            provider,
            id,
            fetch_cover,
            mb_cover_resolution,
            mb_fetch_all_covers,
            discogs_multi_cover,
            itunes_opts,
            bandcamp_opts,
            web_sources,
            cache_db_path,
        } => {
            let req = OnlineReleaseFetchRequest {
                provider,
                id,
                fetch_cover,
                mb_cover_resolution,
                mb_fetch_all_covers,
                discogs_multi_cover,
                itunes_opts,
                bandcamp_opts,
                web_sources,
            };
            lib_state.set_if_present(&cache_db_path);
            let db = lib_state.active_db_mut();
            let (detail, covers) =
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    execute_online_release_fetch_cached(&req, db)
                })) {
                    Ok(pair) => pair,
                    Err(_) => (
                        Err("Internal panic during online release fetch (see logs).".to_string()),
                        None,
                    ),
                };
            emit(WorkerEvent::OnlineReleaseResult {
                detail: Box::new(detail),
                covers,
            });
        }
        WorkerCommand::LibraryCleanup { db_path } => {
            lib_state.cleanup(db_path, emit);
        }
        WorkerCommand::LibraryClear { db_path } => {
            lib_state.clear(db_path, emit);
        }
        WorkerCommand::LibraryRefreshStats { db_path } => {
            lib_state.refresh_stats(db_path, emit);
        }
        WorkerCommand::SyncTagDrafts {
            db_path,
            dirty,
            clean_paths,
        } => {
            match lib_state.open_or_reuse(&db_path) {
                Ok(db) => {
                    if !dirty.is_empty()
                        && let Err(e) = db.upsert_owned_tag_drafts_batch(&dirty)
                    {
                        tracing::warn!(count = dirty.len(), error = %e, "Failed background tag draft save");
                    }
                    if !clean_paths.is_empty()
                        && let Err(e) = db.delete_tag_drafts_for_paths(&clean_paths)
                    {
                        tracing::warn!(count = clean_paths.len(), error = %e, "Failed background tag draft cleanup");
                    }
                }
                Err(e) => {
                    tracing::warn!(db_path = %db_path.display(), error = %e, "Failed opening DB for background tag draft sync");
                }
            }
        }
    }
}
