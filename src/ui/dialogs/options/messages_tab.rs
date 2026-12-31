use eframe::egui;

use crate::core::settings::MessageSettings;
use crate::ui::KrateApp;

pub(super) fn show_messages_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.strong("Show message");
        ui.add_space(4.0);
        ui.checkbox(
            &mut app.settings.messages.notify_after_saving_tags,
            "after save",
        );
        ui.checkbox(
            &mut app.settings.messages.notify_after_actions,
            "after change",
        );
        ui.checkbox(
            &mut app.settings.messages.notify_after_removing_tags,
            "after removing tags",
        );
        ui.checkbox(
            &mut app.settings.messages.confirm_remove_tags,
            "at removing tags",
        );
        ui.checkbox(
            &mut app.settings.messages.confirm_delete_files,
            "at deleting files",
        );
        ui.checkbox(
            &mut app.settings.messages.confirm_unsaved_changes,
            "at unsaved changes",
        );
        ui.add_space(6.0);
        if ui.button("Reset").clicked() {
            app.settings.messages = MessageSettings::default();
        }
    });
}
