use eframe::egui;

use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};

pub(super) fn show_genres_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.checkbox(
        &mut app.settings.use_only_custom_genres,
        "Show only user-defined genres (hide built-in genre presets)",
    );
    ui.add_space(6.0);
    let mut del_genre: Option<usize> = None;
    egui::ScrollArea::vertical()
        .id_salt("custom_genres_scroll")
        .max_height(220.0)
        .show(ui, |ui| {
            for (idx, g) in app.settings.custom_genres.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(g);
                    if small_icon_button(ui, IconKind::Clear, true).clicked() {
                        del_genre = Some(idx);
                    }
                });
            }
        });
    if let Some(idx) = del_genre {
        app.settings.custom_genres.remove(idx);
    }
    ui.separator();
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
                .custom_genres
                .iter()
                .any(|g| g.eq_ignore_ascii_case(&trimmed))
            {
                app.settings.custom_genres.push(trimmed);
            }
            app.dialogs.options.genre_new_input.clear();
        }
    });
}

