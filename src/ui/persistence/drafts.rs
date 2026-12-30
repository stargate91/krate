use std::path::{Path, PathBuf};

use crate::core::library_db::{LibraryDb, normalize_path_key};
use crate::core::model::{CoverArt, CoverEdit, Track};
use crate::ui::KrateApp;

impl KrateApp {
    pub(in crate::ui) fn refresh_active_drafts_cache(&mut self) {
        if let Some(ref db) = self.persistence.db {
            match db.load_tag_drafts_map() {
                Ok(map) => self.persistence.active_drafts_cache = map,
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
                tr.current_tags = draft.tags.clone();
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
        if let Some(ref mut db) = self.persistence.db
            && let Err(e) = db.delete_tag_drafts_for_paths(&[path.to_path_buf()])
        {
            tracing::warn!(path = %path.display(), error = %e, "Failed removing saved tag draft");
        }
    }

    pub(in crate::ui) fn sync_tag_drafts_to_db(&mut self) {
        if self.persistence.discarded_drafts_on_close {
            return;
        }
        let Some(ref mut db) = self.persistence.db else {
            return;
        };
        let mut dirty_items: Vec<(&Track, Option<&[CoverArt]>)> = Vec::new();
        let mut clean_paths: Vec<PathBuf> = Vec::new();
        for tr in &self.ws.tracks {
            if tr.subsong_index.is_some() {
                continue;
            }
            if tr.is_dirty() {
                let covs = match &tr.cover_edit {
                    CoverEdit::Modified(list) => Some(list.as_slice()),
                    CoverEdit::Unchanged { .. } => None,
                };
                dirty_items.push((tr, covs));
            } else {
                clean_paths.push(tr.path.clone());
            }
        }
        if !dirty_items.is_empty()
            && let Err(e) = db.upsert_tag_drafts_batch(&dirty_items)
        {
            tracing::warn!(count = dirty_items.len(), error = %e, "Failed saving tag drafts");
        }
        if !clean_paths.is_empty()
            && let Err(e) = db.delete_tag_drafts_for_paths(&clean_paths)
        {
            tracing::warn!(count = clean_paths.len(), error = %e, "Failed pruning clean tag drafts");
        }
    }

    pub(in crate::ui) fn discard_current_workspace_drafts(&mut self) {
        self.persistence.discarded_drafts_on_close = true;
        let paths: Vec<PathBuf> = self.ws.tracks.iter().map(|t| t.path.clone()).collect();
        for p in &paths {
            self.persistence
                .active_drafts_cache
                .remove(&normalize_path_key(p));
        }
        if let Some(ref mut db) = self.persistence.db
            && let Err(e) = db.delete_tag_drafts_for_paths(&paths)
        {
            tracing::warn!(error = %e, "Failed discarding workspace drafts");
        }
    }
}

