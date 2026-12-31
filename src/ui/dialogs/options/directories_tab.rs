use eframe::egui;

use crate::core::settings::StartupDirectoryMode;
use crate::ui::KrateApp;

pub(super) fn show_directories_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Directories");
        ui.add_space(4.0);
        ui.checkbox(
            &mut app.settings.io.scan_subdirectories,
            "Subdirectories",
        );
        ui.add_space(6.0);

        let field_w = (ui.available_width() - 36.0).max(200.0);
        ui.label("Favorite directory:");
        ui.horizontal(|ui| {
            let mut fav = app
                .settings
                .presets
                .favorite_directory
                .clone()
                .unwrap_or_default();
            if ui
                .add(egui::TextEdit::singleline(&mut fav).desired_width(field_w))
                .changed()
            {
                app.settings.presets.favorite_directory =
                    (!fav.trim().is_empty()).then_some(fav);
            }
            if ui.button("...").clicked() {
                app.pick_favorite_directory_dialog();
            }
        });

        ui.add_space(6.0);
        ui.label("Startup directory:");
        egui::ComboBox::from_id_salt("opt_startup_dir_mode")
            .width(field_w)
            .selected_text(app.settings.io.startup_directory.label())
            .show_ui(ui, |ui| {
                for mode in [
                    StartupDirectoryMode::Empty,
                    StartupDirectoryMode::Previous,
                    StartupDirectoryMode::Favorite,
                ] {
                    if ui
                        .selectable_value(&mut app.settings.io.startup_directory, mode, mode.label())
                        .clicked()
                    {
                        app.settings.io.reload_last_folder_on_startup =
                            mode == StartupDirectoryMode::Previous;
                    }
                }
            });

        ui.add_space(6.0);
        ui.label("Cover art directory:");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.settings.io.cover_art_directory)
                    .desired_width(field_w),
            );
            if ui.button("...").clicked()
                && let Some(dir) = rfd::FileDialog::new().pick_folder()
            {
                app.settings.io.cover_art_directory = dir.display().to_string();
            }
        });
    });
}

