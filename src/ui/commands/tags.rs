use crate::core::model::{CoverEdit, TagData};
use crate::ui::KrateApp;

impl KrateApp {
    pub fn copy_tags_selected(&mut self) {
        let selected = self.ws.selected_tracks_in_display_order();
        if selected.is_empty() {
            return;
        }
        let mut entries = Vec::with_capacity(selected.len());
        for tr in &selected {
            let covers = self.track_effective_covers(tr.id);
            entries.push((tr.current_tags.clone(), covers));
        }
        let count = entries.len();
        let mut sys_cb_err: Option<String> = None;
        match serde_json::to_string(&selected.iter().map(|t| &t.current_tags).collect::<Vec<_>>())
        {
            Ok(json) => match arboard::Clipboard::new() {
                Ok(mut cb) => {
                    if let Err(e) = cb.set_text(format!("KRATE_TAGS_V1:{json}")) {
                        tracing::warn!(error = %e, "Failed writing tags to system clipboard");
                        sys_cb_err = Some(e.to_string());
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Failed opening system clipboard for tag copy");
                    sys_cb_err = Some(e.to_string());
                }
            },
            Err(e) => {
                tracing::warn!(error = %e, "Failed serializing tags for clipboard");
            }
        }
        self.tag_clipboard = entries;
        self.status_message = if let Some(err) = sys_cb_err {
            format!("Copied tags from {count} track(s) (system clipboard warning: {err}).")
        } else {
            format!("Copied tags from {count} track(s).")
        };
    }

    pub fn cut_tags_selected(&mut self) {
        self.copy_tags_selected();
        let s = self.strings();
        let ids: Vec<u64> = self
            .ws
            .selected_tracks_in_display_order()
            .iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let before = self.ws.capture_snapshots(&ids);
        for &id in &ids {
            if let Some(tr) = self.ws.track_by_id_mut(id) {
                tr.current_tags.clear_all();
                tr.cover_edit = CoverEdit::Modified(Vec::new());
            }
        }
        self.ws.push_tag_history(s.hist_cut_tags, before, None);
        self.cover_zoom_texture = None;
        self.cached_cover_summary = None;
        self.editor_sync_needed = true;
        self.ws.view_dirty = true;
        self.ws.sort_needed = true;
        self.status_message = format!("Cut tags from {} track(s).", ids.len());
    }

    pub fn paste_tags_selected(&mut self) {
        let s = self.strings();
        let mut entries = self.tag_clipboard.clone();
        if entries.is_empty() {
            match arboard::Clipboard::new() {
                Ok(mut cb) => match cb.get_text() {
                    Ok(txt) => {
                        if let Some(payload) = txt.strip_prefix("KRATE_TAGS_V1:") {
                            match serde_json::from_str::<Vec<TagData>>(payload) {
                                Ok(parsed) => {
                                    entries = parsed.into_iter().map(|t| (t, None)).collect();
                                }
                                Err(e) => {
                                    tracing::warn!(error = %e, "Invalid KRATE_TAGS_V1 payload in clipboard");
                                    self.status_message =
                                        format!("Invalid clipboard tag payload: {e}");
                                    return;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "Failed reading text from system clipboard");
                        self.status_message = format!("Failed reading clipboard: {e}");
                        return;
                    }
                },
                Err(e) => {
                    tracing::warn!(error = %e, "Failed opening system clipboard");
                    self.status_message = format!("Failed opening clipboard: {e}");
                    return;
                }
            }
        }
        if entries.is_empty() {
            self.status_message = "Tag clipboard is empty.".to_string();
            return;
        }
        let ids: Vec<u64> = self
            .ws
            .selected_tracks_in_display_order()
            .iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let before = self.ws.capture_snapshots(&ids);
        for (pos, &id) in ids.iter().enumerate() {
            let (tags, covers_opt) = &entries[pos % entries.len()];
            if let Some(tr) = self.ws.track_by_id_mut(id) {
                tr.current_tags = tags.clone();
                if let Some(covers) = covers_opt {
                    tr.cover_edit = CoverEdit::Modified(covers.clone());
                }
            }
        }
        self.ws.push_tag_history(s.hist_paste_tags, before, None);
        self.cover_zoom_texture = None;
        self.cached_cover_summary = None;
        self.editor_sync_needed = true;
        self.ws.view_dirty = true;
        self.ws.sort_needed = true;
        self.status_message = format!("Pasted tags to {} track(s) (Ctrl+S to save).", ids.len());
    }

    pub fn has_tag_clipboard(&self) -> bool {
        !self.tag_clipboard.is_empty()
    }

    pub fn copy_tags_as_text_selected(&mut self) {
        let selected = self.ws.selected_tracks_in_display_order();
        if selected.is_empty() {
            return;
        }
        let visible_cols: Vec<_> = self
            .settings
            .column_defs
            .iter()
            .filter(|c| c.visible && c.builtin_id != Some(crate::core::settings::ColumnId::Dirty))
            .collect();
        let total = selected.len();
        let mut lines = Vec::with_capacity(total);
        for (idx, tr) in selected.iter().enumerate() {
            if visible_cols.is_empty() {
                lines.push(format!(
                    "{}\t{}\t{}\t{}",
                    tr.current_tags.artist,
                    tr.current_tags.album,
                    tr.current_tags.formatted_track(),
                    tr.current_tags.title
                ));
            } else {
                let cols: Vec<String> = visible_cols
                    .iter()
                    .map(|col| {
                        crate::core::pattern::format_track_template(
                            tr,
                            idx + 1,
                            total,
                            &col.value_pattern,
                            false,
                        )
                    })
                    .collect();
                lines.push(cols.join("\t"));
            }
        }
        let text = lines.join("\n");
        match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text)) {
            Ok(()) => {
                self.status_message = format!("Copied tags as text from {total} track(s).");
            }
            Err(e) => {
                tracing::warn!(error = %e, "Failed writing tag text to clipboard");
                self.status_message = format!("Failed copying text to clipboard: {e}");
            }
        }
    }

    pub fn revert_selected(&mut self) {
        let s = self.strings();
        let dirty_ids: Vec<u64> = self
            .ws
            .selected_ids
            .iter()
            .copied()
            .filter(|id| self.ws.track_by_id(*id).is_some_and(|t| t.is_dirty()))
            .collect();
        if dirty_ids.is_empty() {
            return;
        }
        let before = self.ws.capture_snapshots(&dirty_ids);
        for &id in &dirty_ids {
            if let Some(tr) = self.ws.track_by_id_mut(id) {
                tr.revert_all();
            }
        }
        self.ws.push_tag_history(s.hist_revert_selected, before, None);
        self.editor_sync_needed = true;
        self.ws.view_dirty = true;
        self.ws.sort_needed = true;
        self.status_message = format!("{} {}", dirty_ids.len(), s.reverted_selected_suffix);
    }

    pub fn revert_all_dirty(&mut self) {
        let s = self.strings();
        let dirty_ids: Vec<u64> = self
            .ws
            .tracks
            .iter()
            .filter(|t| t.is_dirty())
            .map(|t| t.id)
            .collect();
        if dirty_ids.is_empty() {
            return;
        }
        let before = self.ws.capture_snapshots(&dirty_ids);
        for &id in &dirty_ids {
            if let Some(tr) = self.ws.track_by_id_mut(id) {
                tr.revert_all();
            }
        }
        self.ws.push_tag_history(s.hist_revert_all, before, None);
        self.editor_sync_needed = true;
        self.ws.view_dirty = true;
        self.ws.sort_needed = true;
        self.status_message = format!(
            "{} {} {}",
            s.reverted_all_prefix,
            dirty_ids.len(),
            s.reverted_all_suffix
        );
    }
}

