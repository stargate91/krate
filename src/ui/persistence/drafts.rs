use std::path::{Path, PathBuf};

use crate::core::library_db::{LibraryDb, normalize_path_key};
use crate::core::model::{CoverArt, CoverEdit, TagData, Track};
use crate::ui::KrateApp;
use crate::worker::WorkerCommand;

impl KrateApp {
    pub(in crate::ui) fn refresh_active_drafts_cache(&mut self) {
        if let Some(ref db) = self.persistence.db {
            match db.load_tag_drafts_map() {
                Ok(map) => {
                    self.persistence.persisted_draft_keys = map.keys().cloned().collect();
                    self.persistence.active_drafts_cache = map;
                }
                Err(e) => tracing::warn!(error = %e, "Failed loading tag drafts cache"),
            }
        }
    }

    pub(in crate::ui) fn apply_matching_drafts(&mut self, tracks: &mut [Track]) -> usize {
        if self.persistence.active_drafts_cache.is_empty() {
            return 0;
        }
        let mut applied = 0usize;
        for tr in tracks.iter_mut() {
            if tr.subsong_index.is_some() {
                continue;
            }
            let key = normalize_path_key(&tr.path);
            let Some(draft) = self.persistence.active_drafts_cache.get(&key) else {
                continue;
            };
            let Ok((mtime_ns, file_size)) = LibraryDb::file_mtime_and_size(&tr.path) else {
                continue;
            };
            if mtime_ns == draft.mtime_ns && file_size == draft.file_size {
                tr.current_tags = draft.tags.clone().into();
                if let Some(covs) = &draft.covers {
                    tr.cover_edit = CoverEdit::Modified(covs.clone());
                }
                applied += 1;
            }
        }
        applied
    }

    pub(in crate::ui) fn delete_draft_for_track_path(&mut self, path: &Path) {
        let key = normalize_path_key(path);
        self.persistence.active_drafts_cache.remove(&key);
        self.persistence.persisted_draft_keys.remove(&key);
        if let Some(ref mut db) = self.persistence.db
            && let Err(e) = db.delete_tag_drafts_for_paths(&[path.to_path_buf()])
        {
            tracing::warn!(path = %path.display(), error = %e, "Failed removing saved tag draft");
        }
    }

    fn collect_draft_sync_delta(
        &self,
    ) -> (
        Vec<(PathBuf, TagData, Option<Vec<CoverArt>>)>,
        Vec<String>,
        Vec<PathBuf>,
        Vec<String>,
    ) {
        let has_persisted = !self.persistence.persisted_draft_keys.is_empty();
        let mut dirty = Vec::new();
        let mut dirty_keys = Vec::new();
        let mut clean_paths = Vec::new();
        let mut cleaned_keys = Vec::new();

        for tr in &self.ws.tracks {
            if tr.subsong_index.is_some() {
                continue;
            }
            if tr.is_dirty() {
                let covs = match &tr.cover_edit {
                    CoverEdit::Modified(list) => Some(list.clone()),
                    CoverEdit::Unchanged { .. } => None,
                };
                dirty.push((tr.path.clone(), tr.current_tags.to_tag_data(), covs));
                dirty_keys.push(normalize_path_key(&tr.path));
            } else if has_persisted {
                let key = normalize_path_key(&tr.path);
                if self.persistence.persisted_draft_keys.contains(&key) {
                    clean_paths.push(tr.path.clone());
                    cleaned_keys.push(key);
                }
            }
        }
        (dirty, dirty_keys, clean_paths, cleaned_keys)
    }

    pub(in crate::ui) fn sync_tag_drafts_async(&mut self) {
        if self.persistence.discarded_drafts_on_close {
            return;
        }
        let Some(db_path) = self.persistence.db_path.clone() else {
            return;
        };
        let (dirty, dirty_keys, clean_paths, cleaned_keys) = self.collect_draft_sync_delta();
        if dirty.is_empty() && clean_paths.is_empty() {
            return;
        }
        self.persistence.persisted_draft_keys.extend(dirty_keys);
        for k in &cleaned_keys {
            self.persistence.persisted_draft_keys.remove(k);
            self.persistence.active_drafts_cache.remove(k);
        }
        self.worker.send(WorkerCommand::SyncTagDrafts {
            db_path,
            dirty,
            clean_paths,
        });
    }

    pub(in crate::ui) fn sync_tag_drafts_to_db(&mut self) {
        if self.persistence.discarded_drafts_on_close || self.persistence.db.is_none() {
            return;
        }
        let (dirty, dirty_keys, clean_paths, cleaned_keys) = self.collect_draft_sync_delta();
        let Some(ref mut db) = self.persistence.db else {
            return;
        };
        if !dirty.is_empty() {
            match db.upsert_owned_tag_drafts_batch(&dirty) {
                Ok(()) => {
                    self.persistence.persisted_draft_keys.extend(dirty_keys);
                }
                Err(e) => {
                    tracing::warn!(count = dirty.len(), error = %e, "Failed saving tag drafts");
                }
            }
        }
        if !clean_paths.is_empty() {
            match db.delete_tag_drafts_for_paths(&clean_paths) {
                Ok(()) => {
                    for k in &cleaned_keys {
                        self.persistence.persisted_draft_keys.remove(k);
                        self.persistence.active_drafts_cache.remove(k);
                    }
                }
                Err(e) => {
                    tracing::warn!(count = clean_paths.len(), error = %e, "Failed pruning clean tag drafts");
                }
            }
        }
    }

    pub(in crate::ui) fn discard_current_workspace_drafts(&mut self) {
        self.persistence.discarded_drafts_on_close = true;
        let paths: Vec<PathBuf> = self.ws.tracks.iter().map(|t| t.path.clone()).collect();
        for p in &paths {
            let key = normalize_path_key(p);
            self.persistence.active_drafts_cache.remove(&key);
            self.persistence.persisted_draft_keys.remove(&key);
        }
        if let Some(ref mut db) = self.persistence.db
            && let Err(e) = db.delete_tag_drafts_for_paths(&paths)
        {
            tracing::warn!(error = %e, "Failed discarding workspace drafts");
        }
    }
}

