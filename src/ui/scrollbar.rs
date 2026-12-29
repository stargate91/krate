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
