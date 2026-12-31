use eframe::egui;

use crate::core::settings::ThemeMode;
use crate::ui::{KrateApp, apply_theme};

pub(super) fn show_appearance_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.strong("Color Mode");
        ui.add_space(4.0);
        egui::ComboBox::from_id_salt("opt_color_mode_combo")
            .width(220.0)
            .selected_text(app.strings().theme_label(app.settings.ui.theme))
            .show_ui(ui, |ui| {
                for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System] {
                    let label = app.strings().theme_label(mode).to_string();
                    if ui
                        .selectable_value(&mut app.settings.ui.theme, mode, label)
                        .clicked()
                    {
                        apply_theme(ui.ctx(), mode);
                    }
                }
            });
    });

    ui.add_space(8.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.strong("Appearance");
        ui.add_space(4.0);
        ui.checkbox(
            &mut app.settings.ui.show_grid_lines,
            "Display grid lines at file view",
        );
    });
}

