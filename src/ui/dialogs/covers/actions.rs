use crate::core::cover_files::load_cover_from_image_file_typed;
use crate::core::model::{CoverEdit, CoverKind};
use crate::core::platform::{copy_cover_to_clipboard, paste_cover_from_clipboard};
use crate::ui::commands::{pick_cover_image_dialog, save_cover_to_dialog};
use crate::ui::{ActiveDialog, KrateApp};

impl KrateApp {
    pub fn open_manage_covers_dialog(&mut self) {
        let ids: Vec<u64> = self
            .ws
            .selected_tracks_in_display_order()
            .into_iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let mut per_track = Vec::with_capacity(ids.len());
        let mut errors = Vec::new();

        for &id in &ids {
            let list = match self.resolve_track_covers_res(id) {
                Ok(l) => l,
                Err(e) => {
                    errors.push(e);
                    Vec::new()
                }
            };
            per_track.push((id, list));
        }

        if !errors.is_empty() {
            self.status_message = format!("Warning reading some covers: {}", errors[0]);
        }
        self.dialogs.covers.load_from_tracks(ids, per_track);
        self.dialogs.active = ActiveDialog::ManageCovers;
    }

    pub(in crate::ui) fn apply_managed_covers_slots(&mut self) {
        let pending_updates = self.dialogs.covers.take_pending_updates();
        if pending_updates.is_empty() {
            return;
        }

        let changed_ids: Vec<u64> = pending_updates.iter().map(|(id, _)| *id).collect();
        let before = self.ws.capture_snapshots(&changed_ids);
        for (id, new_list) in pending_updates {
            if let Some(tr) = self.ws.track_by_id_mut(id) {
                tr.cover_edit = CoverEdit::Modified(new_list);
            }
        }
        self.ws.push_tag_history("Manage covers", before, None);
        self.covers.selected_idx = 0;
        self.invalidate_selection_caches();
        self.ws.view_dirty = true;
        self.maybe_auto_save();
    }

    pub(in crate::ui) fn manage_covers_add_from_dialog(&mut self) {
        if let Some(path) = pick_cover_image_dialog() {
            match load_cover_from_image_file_typed(&path, CoverKind::Front) {
                Ok(art) => self.dialogs.covers.add_slot_for_all(art),
                Err(e) => self.status_message = e,
            }
        }
    }

    pub(in crate::ui) fn manage_covers_replace_from_dialog(&mut self, idx: usize) {
        let Some(keep_kind) = self.dialogs.covers.slots.get(idx).map(|s| s.art.pic_type) else {
            return;
        };
        if let Some(path) = pick_cover_image_dialog() {
            match load_cover_from_image_file_typed(&path, keep_kind) {
                Ok(art) => self.dialogs.covers.replace_slot_art(idx, art),
                Err(e) => self.status_message = e,
            }
        }
    }

    pub(in crate::ui) fn manage_covers_paste_from_clipboard(&mut self) {
        match paste_cover_from_clipboard(CoverKind::Front) {
            Ok(art) => self.dialogs.covers.add_slot_for_all(art),
            Err(e) => self.status_message = e,
        }
    }

    pub(in crate::ui) fn manage_covers_copy_slot(&mut self, idx: usize) {
        if let Some(slot) = self.dialogs.covers.slots.get(idx) {
            match copy_cover_to_clipboard(&slot.art) {
                Ok(()) => self.status_message = "Cover copied to clipboard.".to_string(),
                Err(e) => self.status_message = e,
            }
        }
    }

    pub(in crate::ui) fn manage_covers_extract_slot(&mut self, idx: usize) {
        let Some(slot) = self.dialogs.covers.slots.get(idx) else {
            return;
        };
        if let Some(res) = save_cover_to_dialog(&slot.art, &format!("cover_{}", idx + 1)) {
            match res {
                Ok(display) => {
                    self.status_message = format!("Saved cover to {display}.");
                }
                Err(e) => {
                    self.status_message = format!("Failed saving cover: {e}");
                }
            }
        }
    }
}

