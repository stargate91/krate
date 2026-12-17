mod batch;
mod columns;
mod musicbrainz;
mod numbering;
mod patterns;

use eframe::egui;

use crate::ui::{ActiveDialog, KrateApp};

pub fn show_dialogs(app: &mut KrateApp, ctx: &egui::Context) {
    match app.dialogs.active {
        ActiveDialog::None => {}
        ActiveDialog::TagToFilename => patterns::show_tag_to_filename(app, ctx),
        ActiveDialog::FilenameToTag => patterns::show_filename_to_tag(app, ctx),
        ActiveDialog::TrackNumbering => numbering::show_track_numbering(app, ctx),
        ActiveDialog::BatchActions => batch::show_batch_actions(app, ctx),
        ActiveDialog::MusicBrainz => musicbrainz::show_musicbrainz_dialog(app, ctx),
        ActiveDialog::Columns => columns::show_columns_dialog(app, ctx),
        ActiveDialog::ScanErrors => columns::show_scan_errors_dialog(app, ctx),
        ActiveDialog::ConfirmClose => show_confirm_close_dialog(app, ctx),
    }
}

fn show_confirm_close_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let dirty = app.dirty_count();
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
