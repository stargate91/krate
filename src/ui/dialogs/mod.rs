mod batch;
mod columns;
mod covers;
mod export;
mod extended;
mod numbering;
mod online_search;
mod options;
mod patterns;
mod scan_errors;
mod widgets;

pub use batch::{BatchDialogState, BatchTab};
pub use columns::ColumnsDialogState;
pub use covers::ManageCoversDialogState;
pub use export::ExportDialogState;
pub use extended::ExtendedTagsDialogState;
pub use online_search::OnlineSearchDialogState;
pub use options::OptionsDialogState;
pub use widgets::{common_extended_field_suggestions, format_string_field};

use eframe::egui;

use crate::ui::{ActiveDialog, KrateApp};

pub fn show_dialogs(app: &mut KrateApp, ctx: &egui::Context) {
    match app.dialogs.active {
        ActiveDialog::None => {}
        ActiveDialog::TagToFilename => patterns::show_tag_to_filename(app, ctx),
        ActiveDialog::FilenameToTag => patterns::show_filename_to_tag(app, ctx),
        ActiveDialog::FilenameToFilename => patterns::show_filename_to_filename(app, ctx),
        ActiveDialog::TextToTag => patterns::show_text_to_tag(app, ctx),
        ActiveDialog::TagToTag => patterns::show_tag_to_tag(app, ctx),
        ActiveDialog::TrackNumbering => numbering::show_track_numbering(app, ctx),
        ActiveDialog::QuickAction => batch::show_quick_action(app, ctx),
        ActiveDialog::BatchActions => batch::show_batch_actions(app, ctx),
        ActiveDialog::ExtendedTags => extended::show_extended_tags(app, ctx),
        ActiveDialog::Export => export::show_export_dialog(app, ctx),
        ActiveDialog::MusicBrainz => online_search::show_online_search_dialog(app, ctx),
        ActiveDialog::Columns => columns::show_columns_dialog(app, ctx),
        ActiveDialog::Options => options::show_options_dialog(app, ctx),
        ActiveDialog::ScanErrors => scan_errors::show_scan_errors_dialog(app, ctx),
        ActiveDialog::ManageCovers => covers::show_manage_covers_dialog(app, ctx),
        ActiveDialog::ConfirmClose => show_confirm_close_dialog(app, ctx),
        ActiveDialog::ConfirmDelete => show_confirm_delete_dialog(app, ctx),
        ActiveDialog::ConfirmStripTags => show_confirm_strip_dialog(app, ctx),
    }
}

fn show_confirm_strip_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let count = app.pending_strip_ids.len();
    let mut open = true;
    let mut confirmed = false;

    egui::Window::new("Confirm Strip All Tags")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!(
                "Remove ALL metadata tags and covers from {count} file(s) immediately on disk?"
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .button(
                        egui::RichText::new("Strip Tags")
                            .color(egui::Color32::from_rgb(235, 90, 90)),
                    )
                    .clicked()
                {
                    confirmed = true;
                }
                if ui.button(s.btn_cancel).clicked() {
                    app.pending_strip_ids.clear();
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if confirmed {
        app.confirm_strip_all_tags();
    } else if !open {
        app.pending_strip_ids.clear();
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_confirm_delete_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let count = app.pending_delete_ids.len();
    let mut open = true;
    let mut confirmed = false;

    egui::Window::new(s.dlg_confirm_delete_title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!("{count} file(s): {}", s.dlg_confirm_delete_body));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .button(
                        egui::RichText::new(s.dlg_delete_confirm_btn)
                            .color(egui::Color32::from_rgb(235, 90, 90)),
                    )
                    .clicked()
                {
                    confirmed = true;
                }
                if ui.button(s.btn_cancel).clicked() {
                    app.pending_delete_ids.clear();
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if confirmed {
        app.confirm_delete_tracks();
    } else if !open {
        app.pending_delete_ids.clear();
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_confirm_close_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let dirty = app.ws.dirty_count();
    let mut open = true;
    let mut save_and_close = false;
    let mut discard_and_close = false;

    egui::Window::new(s.dlg_confirm_close_title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!("{dirty} {}", s.dlg_confirm_close_body_suffix));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(s.dlg_save_and_quit).clicked() {
                    save_and_close = true;
                }
                if ui.button(s.dlg_discard_and_quit).clicked() {
                    discard_and_close = true;
                }
                if ui.button(s.btn_cancel).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if save_and_close {
        app.pending_close_after_save = true;
        app.save_dirty_tracks(false);
        app.dialogs.active = ActiveDialog::None;
    } else if discard_and_close {
        app.allow_close = true;
        app.dialogs.active = ActiveDialog::None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
