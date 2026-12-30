use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::core::cover_ops::decode_cover_thumbnail;
use crate::core::io::read_covers_from_disk;
use crate::core::library_db::{LibraryDb, LibraryStats};
use crate::core::model::{CoverArt, DecodedThumb};

use super::WorkerEvent;

#[derive(Default)]
pub(super) struct WorkerLibraryState {
    pub active_db: Option<PathBuf>,
    pub shared_db_path: Option<Arc<Mutex<Option<PathBuf>>>>,
    cached_db: Option<(PathBuf, LibraryDb)>,
}

impl WorkerLibraryState {
    pub fn with_shared(shared_db_path: Arc<Mutex<Option<PathBuf>>>) -> Self {
        Self {
            active_db: None,
            shared_db_path: Some(shared_db_path),
            cached_db: None,
        }
    }

    fn update_shared(&self) {
        if let Some(ref shared) = self.shared_db_path {
            match shared.lock() {
                Ok(mut guard) => *guard = self.active_db.clone(),
                Err(e) => {
                    tracing::error!(error = %e, "shared_db_path mutex poisoned in worker");
                }
            }
        }
    }

    pub fn set_from_scan(&mut self, enabled: bool, db_path: &Option<PathBuf>) {
        self.active_db = if enabled { db_path.clone() } else { None };
        if !enabled {
            self.cached_db = None;
        }
        self.update_shared();
    }

    pub fn set_if_present(&mut self, db_path: &Option<PathBuf>) {
        if let Some(p) = db_path {
            self.active_db = Some(p.clone());
            self.update_shared();
        }
    }

    pub fn open_or_reuse(&mut self, db_path: &Path) -> Result<&mut LibraryDb, String> {
        let same = self
            .cached_db
            .as_ref()
            .is_some_and(|(p, _)| p.as_path() == db_path);
        if !same {
            let db = LibraryDb::open(db_path)?;
            self.cached_db = Some((db_path.to_path_buf(), db));
        }
        Ok(&mut self.cached_db.as_mut().expect("cached_db populated").1)
    }

    pub fn active_db_mut(&mut self) -> Option<&mut LibraryDb> {
        let path = self.active_db.clone()?;
        match self.open_or_reuse(&path) {
            Ok(db) => Some(db),
            Err(e) => {
                tracing::warn!(db_path = %path.display(), error = %e, "Failed to access active library DB");
                None
            }
        }
    }

    pub fn sync_exact_moves(&mut self, moves: &[(PathBuf, PathBuf)]) {
        if moves.is_empty() {
            return;
        }
        if let Some(db) = self.active_db_mut()
            && let Err(e) = db.rename_paths_batch(moves)
        {
            tracing::warn!(count = moves.len(), error = %e, "Failed syncing exact moves to library DB");
        }
    }

    pub fn sync_dir_renames(&mut self, moves: &[(PathBuf, PathBuf)]) {
        if moves.is_empty() {
            return;
        }
        if let Some(db) = self.active_db_mut() {
            for (old_dir, new_dir) in moves {
                if let Err(e) = db.rename_dir_prefix(old_dir, new_dir) {
                    tracing::warn!(old = %old_dir.display(), new = %new_dir.display(), error = %e, "Failed syncing directory rename to library DB");
                }
            }
        }
    }

    pub fn sync_removals(&mut self, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        if let Some(db) = self.active_db_mut()
            && let Err(e) = db.remove_paths_batch(paths)
        {
            tracing::warn!(count = paths.len(), error = %e, "Failed syncing track removals to library DB");
        }
    }

    pub fn load_covers_with_thumb(
        &mut self,
        path: &Path,
    ) -> Result<(Vec<CoverArt>, Option<DecodedThumb>), String> {
        if let Some(cached) = self
            .active_db_mut()
            .and_then(|db| db.get_covers_with_thumb(path))
        {
            return Ok(cached);
        }
        let covers = read_covers_from_disk(path)?;
        let first_thumb = covers
            .first()
            .and_then(|art| decode_cover_thumbnail(&art.data, 360));
        Ok((covers, first_thumb))
    }

    pub fn cleanup(&mut self, db_path: PathBuf, emit: &impl Fn(WorkerEvent)) {
        self.active_db = Some(db_path.clone());
        self.update_shared();
        match self.open_or_reuse(&db_path) {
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
                Err(e) => {
                    tracing::warn!(db_path = %db_path.display(), error = %e, "Library DB cleanup failed");
                    emit(WorkerEvent::LibraryStatsUpdated {
                        stats: LibraryStats::default(),
                        message: Some(e),
                    });
                }
            },
            Err(e) => {
                tracing::warn!(db_path = %db_path.display(), error = %e, "Failed opening library DB for cleanup");
                emit(WorkerEvent::LibraryStatsUpdated {
                    stats: LibraryStats::default(),
                    message: Some(e),
                });
            }
        }
    }

    pub fn clear(&mut self, db_path: PathBuf, emit: &impl Fn(WorkerEvent)) {
        self.active_db = Some(db_path.clone());
        self.update_shared();
        match self.open_or_reuse(&db_path) {
            Ok(db) => match db.clear() {
                Ok(()) => {
                    let stats = db.stats(&db_path);
                    emit(WorkerEvent::LibraryStatsUpdated {
                        stats,
                        message: Some("Library database cleared.".to_string()),
                    });
                }
                Err(e) => {
                    tracing::warn!(db_path = %db_path.display(), error = %e, "Library DB clear failed");
                    emit(WorkerEvent::LibraryStatsUpdated {
                        stats: LibraryStats::default(),
                        message: Some(e),
                    });
                }
            },
            Err(e) => {
                tracing::warn!(db_path = %db_path.display(), error = %e, "Failed opening library DB for clear");
                emit(WorkerEvent::LibraryStatsUpdated {
                    stats: LibraryStats::default(),
                    message: Some(e),
                });
            }
        }
    }

    pub fn refresh_stats(&mut self, db_path: PathBuf, emit: &impl Fn(WorkerEvent)) {
        self.active_db = Some(db_path.clone());
        self.update_shared();
        match self.open_or_reuse(&db_path) {
            Ok(db) => emit(WorkerEvent::LibraryStatsUpdated {
                stats: db.stats(&db_path),
                message: None,
            }),
            Err(e) => {
                tracing::warn!(db_path = %db_path.display(), error = %e, "Failed to refresh library stats");
                emit(WorkerEvent::LibraryStatsUpdated {
                    stats: LibraryStats::default(),
                    message: Some(e),
                });
            }
        }
    }
}

