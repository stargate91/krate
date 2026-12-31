use eframe::egui;

use crate::core::i18n::Locale;
use crate::ui::KrateApp;

pub(super) fn show_language_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.strong("Language");
        ui.add_space(4.0);
        egui::ComboBox::from_id_salt("opt_locale_combo")
            .width(220.0)
            .selected_text(app.settings.ui.locale.label())
            .show_ui(ui, |ui| {
                for loc in Locale::ALL {
                    ui.selectable_value(&mut app.settings.ui.locale, loc, loc.label());
                }
            });
    });
}

