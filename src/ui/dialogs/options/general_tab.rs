use eframe::egui;

use crate::ui::KrateApp;

pub(super) fn show_general_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.strong("General");
        ui.add_space(4.0);
        ui.checkbox(
            &mut app.settings.general.show_dir_in_window_title,
            "Show current directory in window title",
        );
        ui.checkbox(
            &mut app.settings.general.auto_select_next_on_inline_edit,
            "Automatically select next file when editing in file view",
        );
        ui.checkbox(
            &mut app.settings.general.autocomplete_in_tag_panel,
            "Auto-completion at selection boxes",
        );
        ui.checkbox(
            &mut app.settings.ui.natural_sorting,
            "Use natural sorting",
        );
        ui.checkbox(
            &mut app.settings.general.auto_select_files,
            "Select files automatically",
        );
        ui.checkbox(
            &mut app.settings.general.keep_moved_files_in_list,
            "Keep moved files in file list",
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Custom window title:");
            ui.add_enabled(
                app.settings.general.show_dir_in_window_title,
                egui::TextEdit::singleline(&mut app.settings.general.window_title_pattern)
                    .desired_width(240.0)
                    .hint_text("blank = Krate - <folder>"),
            );
        });
    });
}
