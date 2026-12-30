use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use crate::core::model::{CoverArt, CoverEdit, MultiCoverSummary, Track};
use crate::core::workspace::WorkspaceState;

const MAX_COVER_CACHE_TRACKS: usize = 96;
const MAX_COVER_CACHE_BYTES: usize = 128 * 1024 * 1024;

fn cover_list_bytes(list: &[CoverArt]) -> usize {
    list.iter().map(|c| c.data.len()).sum()
}

/// Pure UI-independent cache of lazily-loaded on-disk cover art and pending worker loads.
#[derive(Debug, Default)]
pub struct CoverCache {
    pub loaded: HashMap<u64, Vec<CoverArt>>,
    pub pending_loads: HashSet<u64>,
    lru_order: VecDeque<u64>,
    loaded_bytes: usize,
}

impl CoverCache {
    pub fn clear(&mut self) {
        self.loaded.clear();
        self.pending_loads.clear();
        self.lru_order.clear();
        self.loaded_bytes = 0;
    }

    pub fn invalidate_track(&mut self, track_id: u64) {
        if let Some(old) = self.loaded.remove(&track_id) {
            self.loaded_bytes = self.loaded_bytes.saturating_sub(cover_list_bytes(&old));
            self.lru_order.retain(|&id| id != track_id);
        }
    }

    pub fn remove_tracks(&mut self, ids: &HashSet<u64>) {
        for id in ids {
            if let Some(old) = self.loaded.remove(id) {
                self.loaded_bytes = self.loaded_bytes.saturating_sub(cover_list_bytes(&old));
            }
            self.pending_loads.remove(id);
        }
        self.lru_order.retain(|id| !ids.contains(id));
    }

    pub fn finish_load(&mut self, track_id: u64, covers: Option<Vec<CoverArt>>) {
        self.pending_loads.remove(&track_id);
        if let Some(list) = covers {
            self.invalidate_track(track_id);
            let added = cover_list_bytes(&list);
            self.loaded.insert(track_id, list);
            self.lru_order.push_back(track_id);
            self.loaded_bytes = self.loaded_bytes.saturating_add(added);
            while (self.loaded.len() > MAX_COVER_CACHE_TRACKS
                || self.loaded_bytes > MAX_COVER_CACHE_BYTES)
                && self.loaded.len() > 1
            {
                let Some(oldest_id) = self.lru_order.pop_front() else {
                    break;
                };
                if let Some(evicted) = self.loaded.remove(&oldest_id) {
                    self.loaded_bytes =
                        self.loaded_bytes.saturating_sub(cover_list_bytes(&evicted));
                }
            }
        }
    }

    /// Returns up to `max_queue` `(track_id, path)` pairs for selected tracks whose on-disk
    /// covers have not yet been loaded or queued, marking them as pending.
    pub fn queue_pending_disk_loads(
        &mut self,
        ws: &WorkspaceState,
        max_selected_scan: usize,
        max_queue: usize,
    ) -> Vec<(u64, PathBuf)> {
        let mut to_load = Vec::new();
        for &id in ws.selected_ids.iter().take(max_selected_scan) {
            let Some(track) = ws.track_by_id(id) else {
                continue;
            };
            if let CoverEdit::Unchanged { cover_count } = track.cover_edit
                && cover_count > 0
                && !self.loaded.contains_key(&id)
                && !self.pending_loads.contains(&id)
            {
                self.pending_loads.insert(id);
                to_load.push((id, track.path.clone()));
                if to_load.len() >= max_queue {
                    break;
                }
            }
        }
        to_load
    }

    pub fn needs_disk_read(&self, ws: &WorkspaceState, ids: &[u64]) -> bool {
        ids.iter().any(|id| {
            ws.track_by_id(*id).is_some_and(|tr| {
                matches!(
                    tr.cover_edit,
                    CoverEdit::Unchanged { cover_count } if cover_count > 0
                ) && !self.loaded.contains_key(id)
            })
        })
    }

    pub fn effective_covers(&self, track: &Track) -> Option<Vec<CoverArt>> {
        match &track.cover_edit {
            CoverEdit::Modified(list) => Some(list.clone()),
            CoverEdit::Unchanged { cover_count: 0 } => Some(Vec::new()),
            CoverEdit::Unchanged { .. } => self.loaded.get(&track.id).cloned(),
        }
    }

    pub fn summarize_selected(&self, ws: &WorkspaceState) -> MultiCoverSummary {
        if ws.selected_ids.is_empty() {
            return MultiCoverSummary::Empty;
        }
        let mut has_any = false;
        let mut has_none = false;
        let mut sample_arts: Option<Vec<CoverArt>> = None;
        let mut has_unloaded_disk_cover = false;

        for &id in &ws.selected_ids {
            let Some(track) = ws.track_by_id(id) else {
                continue;
            };
            match &track.cover_edit {
                CoverEdit::Modified(list) if list.is_empty() => {
                    has_none = true;
                    if has_any {
                        return MultiCoverSummary::Mixed;
                    }
                }
                CoverEdit::Modified(list) => {
                    has_any = true;
                    if has_none {
                        return MultiCoverSummary::Mixed;
                    }
                    if let Some(prev) = &sample_arts {
                        if prev != list {
                            return MultiCoverSummary::Mixed;
                        }
                    } else if has_unloaded_disk_cover {
                        return MultiCoverSummary::Mixed;
                    } else {
                        sample_arts = Some(list.clone());
                    }
                }
                CoverEdit::Unchanged { cover_count: 0 } => {
                    has_none = true;
                    if has_any {
                        return MultiCoverSummary::Mixed;
                    }
                }
                CoverEdit::Unchanged { .. } => {
                    has_any = true;
                    if has_none {
                        return MultiCoverSummary::Mixed;
                    }
                    if let Some(list) = self.loaded.get(&id) {
                        if list.is_empty() {
                            has_none = true;
                            if sample_arts.is_some() {
                                return MultiCoverSummary::Mixed;
                            }
                        } else if let Some(prev) = &sample_arts {
                            if prev != list {
                                return MultiCoverSummary::Mixed;
                            }
                        } else {
                            sample_arts = Some(list.clone());
                        }
                    } else {
                        has_unloaded_disk_cover = true;
                    }
                }
            }
        }

        if has_any && has_none {
            return MultiCoverSummary::Mixed;
        }
        if has_unloaded_disk_cover {
            MultiCoverSummary::SingleOnDisk
        } else if let Some(arts) = sample_arts {
            MultiCoverSummary::SingleLoaded(arts)
        } else {
            MultiCoverSummary::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{AudioProperties, CoverKind, SharedTagData};

    fn dummy_track(id: u64, cover_edit: CoverEdit) -> Track {
        Track {
            id,
            path: PathBuf::from(format!("/music/{id}.flac")),
            file_name: format!("{id}.flac"),
            original_tags: SharedTagData::default(),
            current_tags: SharedTagData::default(),
            original_has_cover: cover_edit.has_cover(),
            original_cover_count: cover_edit.cover_count(),
            cover_edit,
            properties: AudioProperties::default(),
            tag_summary: "FLAC".to_string(),
            tag_read: "Vorbis".to_string(),
            file_size_bytes: 0,
            file_mod_date: String::new(),
            file_create_date: String::new(),
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        }
    }

    #[test]
    fn queue_and_summarize_cover_states() {
        let mut ws = WorkspaceState {
            tracks: vec![
                dummy_track(1, CoverEdit::Unchanged { cover_count: 1 }),
                dummy_track(2, CoverEdit::Unchanged { cover_count: 0 }),
            ],
            ..Default::default()
        };
        ws.rebuild_track_index();

        let mut cache = CoverCache::default();
        assert_eq!(cache.summarize_selected(&ws), MultiCoverSummary::Empty);

        ws.selected_ids.insert(1);
        assert_eq!(
            cache.summarize_selected(&ws),
            MultiCoverSummary::SingleOnDisk
        );
        assert!(cache.needs_disk_read(&ws, &[1]));

        let queued = cache.queue_pending_disk_loads(&ws, 32, 8);
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].0, 1);
        assert!(cache.queue_pending_disk_loads(&ws, 32, 8).is_empty());

        let art = CoverArt {
            pic_type: CoverKind::Front,
            mime_type: "image/png".to_string(),
            description: String::new(),
            data: std::sync::Arc::new(vec![1, 2, 3]),
            width: Some(1),
            height: Some(1),
        };
        cache.finish_load(1, Some(vec![art.clone()]));
        assert!(!cache.needs_disk_read(&ws, &[1]));
        assert_eq!(
            cache.summarize_selected(&ws),
            MultiCoverSummary::SingleLoaded(vec![art])
        );

        ws.selected_ids.insert(2);
        assert_eq!(cache.summarize_selected(&ws), MultiCoverSummary::Mixed);
    }

    #[test]
    fn finish_load_evicts_oldest_when_over_track_cap() {
        let mut cache = CoverCache::default();
        for id in 1..=(MAX_COVER_CACHE_TRACKS as u64 + 10) {
            let art = CoverArt {
                pic_type: CoverKind::Front,
                mime_type: "image/png".to_string(),
                description: String::new(),
                data: std::sync::Arc::new(vec![1, 2, 3, 4]),
                width: Some(1),
                height: Some(1),
            };
            cache.finish_load(id, Some(vec![art]));
        }
        assert_eq!(cache.loaded.len(), MAX_COVER_CACHE_TRACKS);
        assert!(!cache.loaded.contains_key(&1));
        assert!(cache.loaded.contains_key(&(MAX_COVER_CACHE_TRACKS as u64 + 10)));
    }
}
