use std::collections::{BTreeMap, HashMap, HashSet};

use eframe::egui;

use crate::core::cover_files::load_cover_from_image_file_typed;
use crate::core::model::{CoverArt, CoverEdit, CoverKind, FieldKey, Track};
use crate::core::platform::paste_cover_from_clipboard;
use crate::ui::commands::{pick_cover_image_dialog, save_cover_to_dialog};
use crate::ui::{ActiveDialog, KrateApp};

use super::cover_panel::ExtendedCoverAction;

#[derive(Default)]
pub struct ExtendedTagsDialogState {
    pub tab: usize,
    pub target_ids: Vec<u64>,
    pub buffers: BTreeMap<String, String>,
    pub keep: HashMap<String, bool>,
    pub removed: HashSet<String>,
    pub new_field: String,
    pub new_value: String,
    pub lyrics: String,
    pub lyrics_keep: bool,
    pub show_empty_standard: bool,
    pub edit_popup_orig_key: Option<String>,
    pub edit_popup_name: String,
    pub edit_popup_value: String,
    pub covers: Vec<CoverArt>,
    pub covers_keep: bool,
    pub covers_dirty: bool,
    pub cover_idx: usize,
    pub cover_textures: HashMap<String, egui::TextureHandle>,
    pub header_title: String,
    pub error: Option<String>,
}

pub(super) fn apply_extended_changes(app: &mut KrateApp) {
    let s = app.strings();
    let ids = app.dialogs.extended.target_ids.clone();
    let before = app.ws.capture_snapshots(&ids);
    let removed = app.dialogs.extended.removed.clone();
    let buffers = app.dialogs.extended.buffers.clone();
    let keep = app.dialogs.extended.keep.clone();
    let lyrics = app.dialogs.extended.lyrics.clone();
    let lyrics_keep = app.dialogs.extended.lyrics_keep;
    let covers_dirty = app.dialogs.extended.covers_dirty;
    let covers_keep = app.dialogs.extended.covers_keep;
    let new_covers = app.dialogs.extended.covers.clone();

    for &id in &ids {
        if let Some(tr) = app.ws.track_by_id_mut(id) {
            let tags = &mut tr.current_tags;
            for rm in &removed {
                tags.set_any(rm, String::new());
            }
            for (k, val) in &buffers {
                if removed.contains(k) || k == "UNSYNCEDLYRICS" {
                    continue;
                }
                if !keep.get(k).copied().unwrap_or(false) {
                    tags.set_any(k, val.clone());
                }
            }
            if !lyrics_keep {
                tags.set_any("UNSYNCEDLYRICS", lyrics.clone());
            }
            if covers_dirty && !covers_keep {
                tr.cover_edit = CoverEdit::Modified(new_covers.clone());
            }
        }
    }

    app.ws.push_tag_history(s.hist_extended_tags, before, None);
    app.editor.sync_needed = true;
    app.ws.view_dirty = true;
    app.ws.sort_needed = true;
    app.covers.invalidate_selection();
    app.status_message = format!("Updated extended tags on {} track(s).", ids.len());
    app.maybe_auto_save();
}

impl KrateApp {
    pub fn open_extended_tags_dialog(&mut self) {
        let targets = self.ws.target_tracks_for_tool();
        if targets.is_empty() {
            return;
        }
        let ids: Vec<u64> = targets.iter().map(|t| t.id).collect();
        self.load_extended_tags_for_ids(ids);
        self.dialogs.active = ActiveDialog::ExtendedTags;
    }

    pub fn load_extended_tags_for_ids(&mut self, ids: Vec<u64>) {
        let targets: Vec<&Track> = ids
            .iter()
            .filter_map(|id| self.ws.track_by_id(*id))
            .collect();
        if targets.is_empty() {
            return;
        }

        let mut all_keys: Vec<String> = Vec::new();
        for key in FieldKey::ALL {
            all_keys.push(key.canonical_name().to_string());
        }
        for t in &targets {
            for k in t.current_tags.extra.keys() {
                if !all_keys.iter().any(|existing| existing == k) {
                    all_keys.push(k.clone());
                }
            }
        }

        let mut buffers = BTreeMap::new();
        let mut keep = HashMap::new();
        for name in all_keys {
            let first_val = targets[0].current_tags.get_any(&name);
            let same = targets
                .iter()
                .all(|t| t.current_tags.get_any(&name) == first_val);
            if same {
                buffers.insert(name.clone(), first_val);
                keep.insert(name, false);
            } else {
                buffers.insert(name.clone(), String::new());
                keep.insert(name, true);
            }
        }

        let first_lyrics = targets[0].current_tags.get_any("UNSYNCEDLYRICS");
        let lyrics_same = targets
            .iter()
            .all(|t| t.current_tags.get_any("UNSYNCEDLYRICS") == first_lyrics);

        let mut cover_read_failed = false;
        let mut cover_lists: Vec<Vec<CoverArt>> = Vec::with_capacity(ids.len());
        for id in &ids {
            match self.resolve_track_covers_res(*id) {
                Ok(list) => cover_lists.push(list),
                Err(e) => {
                    cover_read_failed = true;
                    self.status_message = format!("Failed reading cover art: {e}");
                    cover_lists.push(Vec::new());
                }
            }
        }
        let first_covers = cover_lists.first().cloned().unwrap_or_default();
        let covers_same = !cover_read_failed && cover_lists.iter().all(|c| c == &first_covers);

        self.dialogs.extended.header_title = if targets.len() == 1 {
            let t = targets[0];
            if t.tag_summary.is_empty() {
                format!("{} — {}", t.properties.format_name, t.file_name)
            } else {
                format!("{} ({}) — {}", t.properties.format_name, t.tag_summary, t.file_name)
            }
        } else {
            format!("{} file(s)", targets.len())
        };
        self.dialogs.extended.tab = 0;
        self.dialogs.extended.target_ids = ids;
        self.dialogs.extended.buffers = buffers;
        self.dialogs.extended.keep = keep;
        self.dialogs.extended.removed.clear();
        self.dialogs.extended.new_field.clear();
        self.dialogs.extended.new_value.clear();
        self.dialogs.extended.edit_popup_orig_key = None;
        self.dialogs.extended.edit_popup_name.clear();
        self.dialogs.extended.edit_popup_value.clear();
        self.dialogs.extended.lyrics = if lyrics_same {
            first_lyrics
        } else {
            String::new()
        };
        self.dialogs.extended.lyrics_keep = !lyrics_same;
        self.dialogs.extended.covers = first_covers;
        self.dialogs.extended.covers_keep = !covers_same;
        self.dialogs.extended.covers_dirty = false;
        self.dialogs.extended.cover_idx = 0;
        self.dialogs.extended.cover_textures.clear();
    }

    pub fn step_extended_tags_target(&mut self, delta: isize) {
        if self.ws.visible_indices.is_empty() {
            return;
        }
        let anchor_id = self
            .dialogs
            .extended
            .target_ids
            .first()
            .copied()
            .unwrap_or_else(|| self.ws.tracks[self.ws.visible_indices[0]].id);
        let cur_vis = self
            .ws
            .visible_indices
            .iter()
            .position(|&idx| self.ws.tracks[idx].id == anchor_id)
            .unwrap_or(0);
        let next_vis = if delta >= 0 {
            (cur_vis + delta as usize).min(self.ws.visible_indices.len() - 1)
        } else {
            cur_vis.saturating_sub((-delta) as usize)
        };
        let next_id = self.ws.tracks[self.ws.visible_indices[next_vis]].id;
        self.ws.selected_ids.clear();
        self.ws.selected_ids.insert(next_id);
        self.ws.selection_anchor_vis_idx = Some(next_vis);
        self.ws.scroll_to_vis_idx = Some(next_vis);
        self.editor.sync_needed = true;
        self.load_extended_tags_for_ids(vec![next_id]);
    }
}

impl ExtendedTagsDialogState {
    pub(super) fn handle_cover_action(&mut self, action: ExtendedCoverAction) {
        match action {
            ExtendedCoverAction::AddFromDialog => {
                if let Some(path) = pick_cover_image_dialog() {
                    match load_cover_from_image_file_typed(&path, CoverKind::Front) {
                        Ok(art) => self.push_cover_slot(art),
                        Err(e) => {
                            tracing::warn!(path = %path.display(), error = %e, "Failed adding cover in Extended Tags");
                            self.error = Some(e);
                        }
                    }
                }
            }
            ExtendedCoverAction::ReplaceFromDialog => {
                let keep_kind = self
                    .covers
                    .get(self.cover_idx)
                    .map(|c| c.pic_type)
                    .unwrap_or(CoverKind::Front);
                if let Some(path) = pick_cover_image_dialog() {
                    match load_cover_from_image_file_typed(&path, keep_kind) {
                        Ok(art) => {
                            if let Some(slot) = self.covers.get_mut(self.cover_idx) {
                                *slot = art;
                            }
                            self.covers_dirty = true;
                            self.covers_keep = false;
                            self.cover_textures.clear();
                            self.error = None;
                        }
                        Err(e) => {
                            tracing::warn!(path = %path.display(), error = %e, "Failed replacing cover in Extended Tags");
                            self.error = Some(e);
                        }
                    }
                }
            }
            ExtendedCoverAction::PasteFromClipboard => {
                match paste_cover_from_clipboard(CoverKind::Front) {
                    Ok(art) => self.push_cover_slot(art),
                    Err(e) => {
                        tracing::warn!(error = %e, "Failed pasting cover in Extended Tags");
                        self.error = Some(e);
                    }
                }
            }
            ExtendedCoverAction::ExportToDialog => {
                if let Some(art) = self.covers.get(self.cover_idx)
                    && let Some(res) = save_cover_to_dialog(art, "cover")
                {
                    match res {
                        Ok(_) => self.error = None,
                        Err(e) => {
                            tracing::warn!(error = %e, "Failed exporting cover from Extended Tags");
                            self.error = Some(format!("Failed saving cover: {e}"));
                        }
                    }
                }
            }
        }
    }

    fn push_cover_slot(&mut self, art: CoverArt) {
        self.covers.push(art);
        self.cover_idx = self.covers.len() - 1;
        self.covers_dirty = true;
        self.covers_keep = false;
        self.cover_textures.clear();
        self.error = None;
    }
}

