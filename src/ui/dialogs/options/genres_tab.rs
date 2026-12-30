use eframe::egui;

use crate::ui::KrateApp;
use crate::ui::dialogs::dialog_bottom_panel;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;

pub(super) fn show_genres_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.checkbox(
        &mut app.settings.presets.use_only_custom_genres,
        "Show only user-defined genres (hide built-in genre presets)",
    );
    ui.add_space(6.0);
    dialog_bottom_panel(ui, "opt_genres_add_panel", |ui| {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.options.genre_new_input)
                    .desired_width(220.0)
                    .hint_text("Add custom genre (e.g. Post-Rock)"),
            );
            let trimmed = app.dialogs.options.genre_new_input.trim().to_string();
            if ui.add_enabled(!trimmed.is_empty(), egui::Button::new("Add")).clicked() {
                if !app
                    .settings
                    .presets
                    .custom_genres
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(&trimmed))
                {
                    app.settings.presets.custom_genres.push(trimmed);
                }
                app.dialogs.options.genre_new_input.clear();
            }
        });
    });

    let mut del_genre: Option<usize> = None;
    let list_h = (ui.available_height() - 2.0).max(120.0);
    krate_scroll_vertical_fill(ui, "custom_genres_scroll", list_h, |ui| {
        for (idx, g) in app.settings.presets.custom_genres.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(g);
                if small_icon_button(ui, IconKind::Clear, true).clicked() {
                    del_genre = Some(idx);
                }
            });
        }
    });
    if let Some(idx) = del_genre {
        app.settings.presets.custom_genres.remove(idx);
    }
}

