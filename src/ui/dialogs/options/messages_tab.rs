use eframe::egui;

use crate::ui::KrateApp;

pub(super) fn show_messages_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.strong("Confirmation Prompts");
    ui.add_space(4.0);
    ui.checkbox(
        &mut app.settings.messages.confirm_delete_files,
        "Ask for confirmation before deleting files from disk",
    );
    ui.checkbox(
        &mut app.settings.messages.confirm_remove_tags,
        "Ask for confirmation before removing all tags from files",
    );

    ui.add_space(8.0);
    ui.separator();
    ui.strong("Completion Notifications");
    ui.add_space(4.0);
    ui.checkbox(
        &mut app.settings.messages.notify_after_saving_tags,
        "Show popup message after saving tags",
    );
    ui.checkbox(
        &mut app.settings.messages.notify_after_removing_tags,
        "Show popup message after removing tags",
    );
    ui.checkbox(
        &mut app.settings.messages.notify_after_actions,
        "Show popup message after applying actions",
    );
}

