use eframe::egui;

use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;

pub(super) fn show_genres_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Genres");
        ui.add_space(4.0);
        ui.checkbox(
            &mut app.settings.presets.use_only_custom_genres,
            "Show only user-defined genres (hide built-in genre presets)",
        );
        ui.add_space(6.0);

        let list_w = ui.available_width();
        let list_h = 200.0;
        let mut del_genre: Option<usize> = None;
        ui.allocate_ui_with_layout(
            egui::vec2(list_w, list_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let inner_h = (list_h - 14.0).max(120.0);
                    krate_scroll_vertical_fill(ui, "custom_genres_scroll", inner_h, |ui| {
                        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                            for (idx, g) in app.settings.presets.custom_genres.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(g);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if small_icon_button(ui, IconKind::Clear, true).clicked()
                                            {
                                                del_genre = Some(idx);
                                            }
                                        },
                                    );
                                });
                            }
                        });
                    });
                });
            },
        );
        if let Some(idx) = del_genre {
            app.settings.presets.custom_genres.remove(idx);
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 62.0).max(160.0);
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.options.genre_new_input)
                    .desired_width(input_w)
                    .hint_text("Add custom genre (e.g. Post-Rock)"),
            );
            let trimmed = app.dialogs.options.genre_new_input.trim().to_string();
            if ui
                .add_enabled(!trimmed.is_empty(), egui::Button::new("Add"))
                .clicked()
            {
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
}

