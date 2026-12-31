use eframe::egui;

use crate::core::settings::default_filename_char_replacements;
use crate::ui::KrateApp;

pub(super) fn show_files_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.strong("Rename Files from Tags");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Illegal character replacements:");
            if ui.small_button("Reset").clicked() {
                app.settings.io.filename_char_replacements = default_filename_char_replacements();
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (src, repl) in &mut app.settings.io.filename_char_replacements {
                ui.label(egui::RichText::new(src.as_str()).monospace());
                ui.add(egui::TextEdit::singleline(repl).desired_width(26.0));
            }
        });
        ui.checkbox(
            &mut app.settings.patterns.pad_track_in_pattern,
            "Zero-pad track numbers (01) in Tag -> Filename",
        );
        ui.checkbox(
            &mut app.settings.io.prune_empty_dirs_on_move,
            "Remove empty parent folders after moving/renaming files",
        );
        ui.checkbox(
            &mut app.settings.io.move_companion_files_on_rename,
            "Move companion files (.jpg, .cue, .log, ...) when moving/renaming",
        );
    });

    ui.add_space(8.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.strong("Write Files");
        ui.add_space(4.0);
        ui.checkbox(
            &mut app.settings.io.preserve_mtime,
            "Preserve file modification time when saving tags",
        );
    });
}

