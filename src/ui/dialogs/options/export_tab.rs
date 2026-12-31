use eframe::egui;

use crate::core::export::default_export_configs_dir;
use crate::ui::KrateApp;

pub(super) fn show_export_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.strong("Export");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Default output filename:");
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.export.per_file_expr)
                    .desired_width(240.0)
                    .hint_text("%_folderpath%export.txt"),
            );
        });
        ui.checkbox(&mut app.dialogs.export.per_file, "One file per directory");
        ui.checkbox(&mut app.dialogs.export.append, "Append data");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Reload Templates").clicked() {
                app.definitions.reload_export_templates();
            }
            if ui.button("Open Export Folder").clicked() {
                let dir = default_export_configs_dir();
                if let Err(e) = std::fs::create_dir_all(&dir) {
                    tracing::warn!(dir = %dir.display(), error = %e, "Failed creating export directory");
                    app.status_message = format!("Failed creating export folder: {e}");
                } else if let Err(e) = open::that(&dir) {
                    tracing::warn!(dir = %dir.display(), error = %e, "Failed opening export directory");
                    app.status_message = format!("Failed opening export folder: {e}");
                }
            }
        });
    });
}

