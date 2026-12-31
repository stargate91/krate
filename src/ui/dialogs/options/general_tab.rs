use eframe::egui;

use crate::ui::KrateApp;

pub(super) fn show_general_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.strong("General Behavior");
    ui.add_space(4.0);
    ui.checkbox(
        &mut app.settings.general.autocomplete_in_tag_panel,
        "Show field history suggestions (auto-complete) in Tag Panel",
    );
    ui.checkbox(
        &mut app.settings.general.auto_select_files,
        "Automatically select first track when opening folder",
    );
    ui.checkbox(
        &mut app.settings.ui.natural_sorting,
        "Natural sorting (1, 2, 10 instead of 1, 10, 2)",
    );
    ui.checkbox(
        &mut app.settings.ui.show_grid_lines,
        "Show grid lines in File List",
    );
    ui.checkbox(
        &mut app.settings.general.show_in_system_tray,
        "Minimize / keep notification tray preference",
    );
    ui.add_space(8.0);
    ui.strong("Window Title");
    ui.horizontal(|ui| {
        ui.label("Titlebar format:");
        ui.add(
            egui::TextEdit::singleline(&mut app.settings.general.window_title_pattern)
                .desired_width(280.0)
                .hint_text("blank = Krate - %_workingpath%"),
        );
    });
}

