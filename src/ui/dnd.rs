use std::path::PathBuf;

use eframe::egui;

use crate::core::cover_files::is_supported_cover_image_path;
use crate::core::model::CoverKind;
use crate::ui::KrateApp;

impl KrateApp {
    pub(super) fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let (dropped, drop_pos, shift_held) = ctx.input(|i| {
            let dropped: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect();
            (dropped, i.pointer.latest_pos(), i.modifiers.shift)
        });
        if dropped.is_empty() {
            return;
        }

        let over_cover = match (self.covers.drop_rect, drop_pos) {
            (Some(r), Some(pos)) => r.contains(pos),
            _ => false,
        };
        let is_single_image = dropped.len() == 1 && is_supported_cover_image_path(&dropped[0]);
        if over_cover && is_single_image {
            if self.ws.selected_ids.is_empty() {
                self.status_message =
                    "Select at least one track before dropping a cover image.".to_string();
            } else {
                self.apply_cover_from_image_path(&dropped[0], CoverKind::Front, shift_held);
            }
        } else {
            self.scan_paths(dropped, shift_held);
        }
    }
}

