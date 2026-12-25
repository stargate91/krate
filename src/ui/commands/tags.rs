use crate::core::model::{CoverEdit, TagData};
use crate::ui::KrateApp;

impl KrateApp {
    pub fn copy_tags_selected(&mut self) {
        let selected = self.selected_tracks_in_display_order();
        if selected.is_empty() {
            return;
        }
        let mut entries = Vec::with_capacity(selected.len());
        for tr in &selected {
            let covers = self.track_effective_covers(tr.id);
            entries.push((tr.current_tags.clone(), covers));
        }
        let count = entries.len();
        if let Ok(json) =
            serde_json::to_string(&selected.iter().map(|t| &t.current_tags).collect::<Vec<_>>())
            && let Ok(mut cb) = arboard::Clipboard::new()
        {
            let _ = cb.set_text(format!("KRATE_TAGS_V1:{json}"));
        }
        self.tag_clipboard = entries;
        self.status_message = format!("Copied tags from {count} track(s).");
    }

    pub fn cut_tags_selected(&mut self) {
        self.copy_tags_selected();
        let s = self.strings();
        let ids: Vec<u64> = self
            .selected_tracks_in_display_order()
            .iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&ids);
        for &id in &ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].current_tags.clear_all();
                self.tracks[idx].cover_edit = CoverEdit::Modified(Vec::new());
            }
        }
        self.push_tag_history(s.hist_cut_tags, before, None);
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!("Cut tags from {} track(s).", ids.len());
    }

    pub fn paste_tags_selected(&mut self) {
        let s = self.strings();
        let mut entries = self.tag_clipboard.clone();
        if entries.is_empty()
            && let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(txt) = cb.get_text()
            && let Some(payload) = txt.strip_prefix("KRATE_TAGS_V1:")
            && let Ok(parsed) = serde_json::from_str::<Vec<TagData>>(payload)
        {
            entries = parsed.into_iter().map(|t| (t, None)).collect();
        }
        if entries.is_empty() {
            self.status_message = "Tag clipboard is empty.".to_string();
            return;
        }
        let ids: Vec<u64> = self
            .selected_tracks_in_display_order()
            .iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&ids);
        for (pos, &id) in ids.iter().enumerate() {
            let (tags, covers_opt) = &entries[pos % entries.len()];
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].current_tags = tags.clone();
                if let Some(covers) = covers_opt {
                    self.tracks[idx].cover_edit = CoverEdit::Modified(covers.clone());
                }
            }
        }
        self.push_tag_history(s.hist_paste_tags, before, None);
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!("Pasted tags to {} track(s) (Ctrl+S to save).", ids.len());
    }

    pub fn has_tag_clipboard(&self) -> bool {
        !self.tag_clipboard.is_empty()
    }

    pub fn revert_selected(&mut self) {
        let s = self.strings();
        let dirty_ids: Vec<u64> = self
            .selected_ids
            .iter()
            .copied()
            .filter(|id| {
                self.track_index_by_id
                    .get(id)
                    .is_some_and(|&idx| self.tracks[idx].is_dirty())
            })
            .collect();
        if dirty_ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&dirty_ids);
        for &id in &dirty_ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].revert_all();
            }
        }
        self.push_tag_history(s.hist_revert_selected, before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!("{} {}", dirty_ids.len(), s.reverted_selected_suffix);
    }

    pub fn revert_all_dirty(&mut self) {
        let s = self.strings();
        let dirty_ids: Vec<u64> = self
            .tracks
            .iter()
            .filter(|t| t.is_dirty())
            .map(|t| t.id)
            .collect();
        if dirty_ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&dirty_ids);
        for &id in &dirty_ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].revert_all();
            }
        }
        self.push_tag_history(s.hist_revert_all, before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!(
            "{} {} {}",
            s.reverted_all_prefix,
            dirty_ids.len(),
            s.reverted_all_suffix
        );
    }
}

