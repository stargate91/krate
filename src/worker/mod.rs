use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use rayon::prelude::*;
use walkdir::WalkDir;

use crate::core::io::{
    SaveOptions, is_supported_audio, read_cover_from_disk, read_track, rename_track_file,
    rename_track_to_path, save_track_with_options,
};
use crate::core::model::{CoverArt, Track};
use crate::core::musicbrainz::{
    MbReleaseDetail, MbReleaseSummary, fetch_cover_art, fetch_release_detail, search_releases,
};

#[derive(Debug)]
pub enum WorkerCommand {
    ScanPaths {
        paths: Vec<PathBuf>,
        append: bool,
    },
    SaveTracks {
        tracks: Vec<Track>,
        options: SaveOptions,
    },
    RenameTracks {
        jobs: Vec<(u64, PathBuf, String)>,
    },
    MoveTracksExact {
        jobs: Vec<(u64, PathBuf, PathBuf)>,
        label: String,
    },
    LoadCover {
        track_id: u64,
        path: PathBuf,
    },
    SearchMusicBrainz {
        artist: String,
        album: String,
    },
    FetchMusicBrainzRelease {
        mbid: String,
        fetch_cover: bool,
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
    CoverLoaded {
        track_id: u64,
        cover: Result<Option<CoverArt>, String>,
    },
    MusicBrainzSearchResult(Result<Vec<MbReleaseSummary>, String>),
    MusicBrainzReleaseResult {
        detail: Result<MbReleaseDetail, String>,
        cover: Option<Result<CoverArt, String>>,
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

                while let Ok(cmd) = cmd_rx.recv() {
                    match cmd {
                        WorkerCommand::ScanPaths { paths, append } => {
                            cancel_clone.store(false, Ordering::Relaxed);
                            handle_scan(&paths, append, &cancel_clone, &next_id, &emit);
                        }
                        WorkerCommand::SaveTracks { tracks, options } => {
                            handle_save(tracks, options, &emit);
                        }
                        WorkerCommand::RenameTracks { jobs } => {
                            handle_rename(jobs, &emit);
                        }
                        WorkerCommand::MoveTracksExact { jobs, label } => {
                            handle_move_exact(jobs, label, &emit);
                        }
                        WorkerCommand::LoadCover { track_id, path } => {
                            let cover = read_cover_from_disk(&path);
                            emit(WorkerEvent::CoverLoaded { track_id, cover });
                        }
                        WorkerCommand::SearchMusicBrainz { artist, album } => {
                            let res = search_releases(&artist, &album);
                            emit(WorkerEvent::MusicBrainzSearchResult(res));
                        }
                        WorkerCommand::FetchMusicBrainzRelease { mbid, fetch_cover } => {
                            let detail = fetch_release_detail(&mbid);
                            let cover = if fetch_cover && detail.is_ok() {
                                Some(fetch_cover_art(&mbid))
                            } else {
                                None
                            };
                            emit(WorkerEvent::MusicBrainzReleaseResult { detail, cover });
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
            // Cancel any in-flight scan before queuing the new one.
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

fn collect_audio_files(paths: &[PathBuf], cancel: &AtomicBool) -> Vec<PathBuf> {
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
            for entry in WalkDir::new(root).follow_links(false).into_iter().flatten() {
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
    cancel: &AtomicBool,
    next_id: &AtomicU64,
    emit: &impl Fn(WorkerEvent),
) {
    let files = collect_audio_files(paths, cancel);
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

        let results: Vec<(PathBuf, Result<Track, String>)> = chunk
            .par_iter()
            .map(|path| {
                let id = next_id.fetch_add(1, Ordering::Relaxed);
                (path.clone(), read_track(path, id))
            })
            .collect();

        let mut tracks = Vec::with_capacity(results.len());
        let mut batch_errors = Vec::new();
        for (path, res) in results {
            scanned += 1;
            match res {
                Ok(t) => tracks.push(t),
                Err(err) => {
                    errors += 1;
                    batch_errors.push((path, err));
                }
            }
        }

        emit(WorkerEvent::ScanBatch {
            tracks,
            scanned,
            total,
            errors: batch_errors,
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

    for (idx, chunk) in tracks.chunks(32).enumerate() {
        let results: Vec<(u64, Result<(), String>)> = chunk
            .par_iter()
            .map(|t| (t.id, save_track_with_options(t, options)))
            .collect();

        for (id, res) in results {
            match res {
                Ok(()) => {
                    saved += 1;
                    emit(WorkerEvent::TrackSaved { track_id: id });
                }
                Err(error) => {
                    failed += 1;
                    emit(WorkerEvent::TrackSaveError {
                        track_id: id,
                        error,
                    });
                }
            }
        }

        let done = ((idx + 1) * 32).min(total);
        emit(WorkerEvent::SaveProgress { done, total });
    }

    emit(WorkerEvent::SaveFinished { saved, failed });
}

fn handle_rename(jobs: Vec<(u64, PathBuf, String)>, emit: &impl Fn(WorkerEvent)) {
    let mut renamed = 0usize;
    let mut failed = 0usize;
    let mut moves = Vec::new();

    for (track_id, old_path, new_name) in jobs {
        match rename_track_file(&old_path, &new_name) {
            Ok(new_path) => {
                renamed += 1;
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

    emit(WorkerEvent::RenameFinished {
        renamed,
        failed,
        moves,
        record_history: true,
        label: "Tag -> Filename rename".to_string(),
    });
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

