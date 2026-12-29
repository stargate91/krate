use std::hash::Hash;

use eframe::egui::{self, IdSalt, scroll_area::ScrollAreaOutput};
use rack_ui::RackScrollAreaExt;

/// Renders a vertical `ScrollArea` using the unified rack-ui floating overlay scrollbar.
pub fn krate_scroll_vertical<R>(
    ui: &mut egui::Ui,
    id_salt: impl Hash + std::fmt::Debug,
    max_height: Option<f32>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> ScrollAreaOutput<R> {
    let mut area = egui::ScrollArea::vertical().id_salt(IdSalt::new(&id_salt));
    if let Some(mh) = max_height {
        area = area.max_height(mh);
    }
    area.show_rack(ui, add_contents)
}

/// Renders a vertical `ScrollArea` that fills its allocated container width and height
/// so overlay scrollbars stay anchored to the right border of bordered panels.
pub fn krate_scroll_vertical_fill<R>(
    ui: &mut egui::Ui,
    id_salt: impl Hash + std::fmt::Debug,
    height: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> ScrollAreaOutput<R> {
    egui::ScrollArea::vertical()
        .id_salt(IdSalt::new(&id_salt))
        .min_scrolled_height(height)
        .max_height(height)
        .auto_shrink([false, false])
        .show_rack(ui, add_contents)
}
