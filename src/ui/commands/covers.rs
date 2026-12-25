use std::path::Path;

use crate::core::actions::{CoverModifyOp, apply_cover_modify_to_list};
use crate::core::cover_ops::load_cover_from_image_file_typed;
use crate::core::model::{CoverArt, CoverEdit, CoverKind, MultiCoverSummary, Track};
use crate::core::platform::{copy_cover_to_clipboard, paste_cover_from_clipboard};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

impl KrateApp {
    pub fn replace_selected_cover_from_dialog(&mut self, append: bool) {
        if self.ws.selected_ids.is_empty() {
            return;
        }
        if let Some(img_path) = rfd::FileDialog::new()
            .add_filter("Images", &["jpg", "jpeg", "png", "webp", "bmp", "gif"])
            .pick_file()
        {
            self.apply_cover_from_image_path(&img_path, CoverKind::Front, append);
        }
    }

    pub fn apply_cover_from_image_path(
        &mut self,
        img_path: &Path,
        kind: CoverKind,
        append: bool,
    ) {
        let s = self.strings();
        match load_cover_from_image_file_typed(img_path, kind) {
            Ok(art) => {
                if append {
                    self.append_cover_to_selected(art);
                } else {
                    self.apply_cover_to_selected(Some(art));
                }
                self.status_message = format!(
                    "{} ({}).",
                    s.cover_set_prefix,
                    img_path.file_name().and_then(|n| n.to_str()).unwrap_or("")
                );
            }
            Err(err) => {
                self.status_message = err;
            }
        }
    }

    pub fn apply_cover_to_selected(&mut self, cover: Option<CoverArt>) {
        let list = cover.map(|c| vec![c]).unwrap_or_default();
        let label = if list.is_empty() {
            self.strings().hist_cover_remove
        } else {
            self.strings().hist_cover_replace
        };
        self.apply_cover_list_to_selected(list, label);
    }

    pub fn apply_cover_list_to_selected(&mut self, covers: Vec<CoverArt>, label: &str) {
        let ids: Vec<u64> = self.ws.selected_ids.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        let before = self.ws.capture_snapshots(&ids);
        for &id in &ids {
            if let Some(tr) = self.ws.track_by_id_mut(id) {
                tr.cover_edit = CoverEdit::Modified(covers.clone());
            }
        }
        self.ws.push_tag_history(label, before, None);
        self.selected_cover_idx = 0;
        self.invalidate_selection_caches();
        self.ws.view_dirty = true;
    }

    fn needs_disk_cover_read(&self, ids: &[u64]) -> bool {
        self.cover_cache.needs_disk_read(&self.ws, ids)
    }

    fn modify_selected_covers(
        &mut self,
        op: CoverModifyOp,
        history_label: &str,
        step_back_idx: bool,
        clear_tex: bool,
    ) {
        let ids: Vec<u64> = self.ws.selected_ids.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        let before = self.ws.capture_snapshots(&ids);
        if self.needs_disk_cover_read(&ids) {
            let tracks: Vec<Track> = ids
                .iter()
                .filter_map(|id| self.ws.track_by_id(*id).cloned())
                .collect();
            self.pending_cover_history = Some((history_label.to_string(), before));
            if step_back_idx {
                self.selected_cover_idx = self.selected_cover_idx.saturating_sub(1);
            }
            self.worker.send(WorkerCommand::ModifyCovers { tracks, op });
            return;
        }
        for &id in &ids {
            let Some(mut current) = self
                .track_effective_covers(id)
                .or_else(|| matches!(op, CoverModifyOp::Append(_) | CoverModifyOp::RemoveAt(_)).then(Vec::new))
            else {
                continue;
            };
            if apply_cover_modify_to_list(&mut current, &op)
                && let Some(tr) = self.ws.track_by_id_mut(id)
            {
                tr.cover_edit = CoverEdit::Modified(current);
            }
        }
        self.ws.push_tag_history(history_label, before, None);
        if step_back_idx {
            self.selected_cover_idx = self.selected_cover_idx.saturating_sub(1);
        }
        if clear_tex {
            self.cover_zoom_texture = None;
        }
        self.cached_cover_summary = None;
        self.editor_sync_needed = true;
        self.ws.view_dirty = true;
    }

    pub fn append_cover_to_selected(&mut self, art: CoverArt) {
        let label = self.strings().hist_cover_replace;
        self.modify_selected_covers(CoverModifyOp::Append(art), label, false, true);
    }

    pub fn remove_current_cover_from_selected(&mut self) {
        let label = self.strings().hist_cover_remove;
        let idx = self.selected_cover_idx;
        self.modify_selected_covers(CoverModifyOp::RemoveAt(idx), label, true, true);
    }

    pub fn set_selected_cover_kind(&mut self, cover_idx: usize, kind: CoverKind) {
        let label = self.strings().hist_cover_replace;
        self.modify_selected_covers(
            CoverModifyOp::SetKind { cover_idx, kind },
            label,
            false,
            false,
        );
    }

    pub fn copy_selected_cover(&mut self) {
        let s = self.strings();
        let Some(first_id) = self.ws.selected_ids.iter().next().copied() else {
            return;
        };
        let covers = self.track_effective_covers(first_id).unwrap_or_default();
        let art = covers
            .get(self.selected_cover_idx)
            .or_else(|| covers.first());
        let Some(art) = art else {
            self.status_message = s.cover_none_to_export.to_string();
            return;
        };
        match copy_cover_to_clipboard(art) {
            Ok(()) => {
                self.status_message = "Cover copied to clipboard.".to_string();
            }
            Err(e) => {
                self.status_message = e;
            }
        }
    }

    pub fn paste_cover_to_selected(&mut self, append: bool) {
        if self.ws.selected_ids.is_empty() {
            return;
        }
        match paste_cover_from_clipboard(CoverKind::Front) {
            Ok(art) => {
                if append {
                    self.append_cover_to_selected(art);
                } else {
                    self.apply_cover_to_selected(Some(art));
                }
                self.status_message = format!("{} (clipboard).", self.strings().cover_set_prefix);
            }
            Err(e) => {
                self.status_message = e;
            }
        }
    }

    pub fn track_effective_covers(&self, track_id: u64) -> Option<Vec<CoverArt>> {
        let track = self.ws.track_by_id(track_id)?;
        self.cover_cache.effective_covers(track)
    }

    pub(in crate::ui) fn resolve_track_covers_res(&self, track_id: u64) -> Result<Vec<CoverArt>, String> {
        if let Some(cached) = self.track_effective_covers(track_id) {
            return Ok(cached);
        }
        let tr = self
            .ws
            .track_by_id(track_id)
            .ok_or_else(|| format!("Track ID {track_id} not found."))?;
        crate::core::io::read_covers_from_disk(&tr.path).map_err(|e| {
            tracing::warn!(path = %tr.path.display(), error = %e, "Failed reading disk covers");
            e
        })
    }

    pub fn open_manage_covers_dialog(&mut self) {
        let Some(&first_id) = self.ws.selected_ids.iter().next() else {
            return;
        };
        match self.resolve_track_covers_res(first_id) {
            Ok(list) => {
                self.dialogs.covers.list = list;
                self.dialogs.covers.textures.clear();
                self.dialogs.active = ActiveDialog::ManageCovers;
            }
            Err(e) => {
                self.status_message = format!("Failed reading covers: {e}");
            }
        }
    }

    pub(in crate::ui) fn apply_managed_covers(&mut self, covers: Vec<CoverArt>, merge_mode: bool) {
        let ids: Vec<u64> = self.ws.selected_ids.iter().copied().collect();
        let before = self.ws.capture_snapshots(&ids);
        let mut errors = Vec::new();
        for &id in &ids {
            let existing = if merge_mode {
                match self.resolve_track_covers_res(id) {
                    Ok(list) => list,
                    Err(e) => {
                        errors.push(e);
                        continue;
                    }
                }
            } else {
                Vec::new()
            };
            if let Some(tr) = self.ws.track_by_id_mut(id) {
                let mut combined = existing;
                for c in &covers {
                    if !combined.iter().any(|e| e.data == c.data && e.pic_type == c.pic_type) {
                        combined.push(c.clone());
                    }
                }
                tr.cover_edit = CoverEdit::Modified(combined);
            }
        }
        self.ws.push_tag_history("Manage covers", before, None);
        self.selected_cover_idx = 0;
        self.invalidate_selection_caches();
        self.dialogs.covers.textures.clear();
        self.ws.view_dirty = true;
        if !errors.is_empty() {
            self.status_message = format!(
                "Manage covers skipped {} track(s) due to cover read errors: {}",
                errors.len(),
                errors[0]
            );
        }
        self.maybe_auto_save();
    }

    pub fn export_selected_cover(&mut self) {
        let s = self.strings();
        let Some(first_id) = self.ws.selected_ids.iter().next().copied() else {
            return;
        };
        let covers = match self.resolve_track_covers_res(first_id) {
            Ok(c) => c,
            Err(e) => {
                self.status_message = format!("Failed reading cover to export: {e}");
                return;
            }
        };
        let Some(art) = covers
            .get(self.selected_cover_idx)
            .or_else(|| covers.first())
            .cloned()
        else {
            self.status_message = s.cover_none_to_export.to_string();
            return;
        };
        let ext = match art.mime_type.as_str() {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        if let Some(save_path) = rfd::FileDialog::new()
            .set_file_name(format!("cover.{ext}"))
            .save_file()
        {
            match std::fs::write(&save_path, art.data.as_ref()) {
                Ok(()) => {
                    self.status_message =
                        format!("{} {}", s.cover_saved_prefix, save_path.display());
                }
                Err(e) => {
                    self.status_message = format!("{} {e}", s.cover_export_err_prefix);
                }
            }
        }
    }

    pub fn ensure_selected_covers_loaded(&mut self) {
        for (id, path) in self.cover_cache.queue_pending_disk_loads(&self.ws, 32, 8) {
            self.worker.send(WorkerCommand::LoadCovers {
                track_id: id,
                path,
            });
        }
    }

    pub fn summarize_selected_cover(&mut self) -> MultiCoverSummary {
        if let Some(cached) = &self.cached_cover_summary {
            return cached.clone();
        }
        let summary = self.cover_cache.summarize_selected(&self.ws);
        self.cached_cover_summary = Some(summary.clone());
        summary
    }
}

