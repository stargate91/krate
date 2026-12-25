use std::path::{Path, PathBuf};

use crate::core::io::read_covers_from_disk;
use crate::core::library_db::{LibraryDb, LibraryStats};
use crate::core::model::CoverArt;

use super::WorkerEvent;

#[derive(Default)]
pub(super) struct WorkerLibraryState {
    pub active_db: Option<PathBuf>,
}

impl WorkerLibraryState {
    pub fn set_from_scan(&mut self, enabled: bool, db_path: &Option<PathBuf>) {
        self.active_db = if enabled { db_path.clone() } else { None };
    }

    pub fn set_if_present(&mut self, db_path: &Option<PathBuf>) {
        if let Some(p) = db_path {
            self.active_db = Some(p.clone());
        }
    }

    pub fn sync_rename_jobs(&self, jobs: &[(u64, PathBuf, String)]) {
        if let Some(ref db_path) = self.active_db
            && let Ok(db) = LibraryDb::open(db_path)
        {
            for (_, old_p, new_name) in jobs {
                let p = Path::new(new_name);
                if p.is_absolute() {
                    db.rename_path(old_p, p);
                } else if let Some(parent) = old_p.parent() {
                    db.rename_path(old_p, &parent.join(new_name));
                }
            }
        }
    }

    pub fn sync_exact_moves(&self, jobs: &[(u64, PathBuf, PathBuf)]) {
        if let Some(ref db_path) = self.active_db
            && let Ok(db) = LibraryDb::open(db_path)
        {
            for (_, old_p, new_p) in jobs {
                db.rename_path(old_p, new_p);
            }
        }
    }

    pub fn sync_removals(&self, jobs: &[(u64, PathBuf)]) {
        if let Some(ref db_path) = self.active_db
            && let Ok(db) = LibraryDb::open(db_path)
        {
            for (_, p) in jobs {
                db.remove_path(p);
            }
        }
    }

    pub fn load_covers(&self, path: &Path) -> Result<Vec<CoverArt>, String> {
        let cached = self
            .active_db
            .as_ref()
            .and_then(|db_path| LibraryDb::open(db_path).ok())
            .and_then(|db| db.get_covers(path));
        match cached {
            Some(list) => Ok(list),
            None => read_covers_from_disk(path),
        }
    }

    pub fn cleanup(&mut self, db_path: PathBuf, emit: &impl Fn(WorkerEvent)) {
        self.active_db = Some(db_path.clone());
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

    pub fn clear(&mut self, db_path: PathBuf, emit: &impl Fn(WorkerEvent)) {
        self.active_db = Some(db_path.clone());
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

    pub fn refresh_stats(&mut self, db_path: PathBuf, emit: &impl Fn(WorkerEvent)) {
        self.active_db = Some(db_path.clone());
        if let Ok(db) = LibraryDb::open(&db_path) {
            emit(WorkerEvent::LibraryStatsUpdated {
                stats: db.stats(&db_path),
                message: None,
            });
        }
    }
}

