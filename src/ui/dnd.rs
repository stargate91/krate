use std::path::PathBuf;

use eframe::egui;

use crate::core::cover_files::is_supported_cover_image_path;
use crate::core::model::CoverKind;
use crate::ui::KrateApp;

pub(super) fn render_dnd_overlay(ctx: &egui::Context, text: &str, tokens: &rack_ui::ThemeTokens) {
    let screen_rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("dnd_overlay"),
    ));
    painter.rect_filled(
        screen_rect,
        0.0,
        egui::Color32::from_rgba_unmultiplied(
            tokens.accent.r(),
            tokens.accent.g(),
            tokens.accent.b(),
            105,
        ),
    );
    painter.text(
        screen_rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        rack_ui::semibold_font(18.0),
        egui::Color32::WHITE,
    );
}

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

