use eframe::egui;

use crate::ui::dialogs::dialog_footer;
use crate::ui::{ActiveDialog, KrateApp};

enum DestructiveConfirmOutcome {
    Confirmed,
    Cancelled,
    Pending,
}

fn show_destructive_confirm_dialog(
    ctx: &egui::Context,
    title: &str,
    body: &str,
    confirm_label: &str,
    cancel_label: &str,
) -> DestructiveConfirmOutcome {
    let mut open = true;
    let mut confirmed = false;
    let mut cancelled = false;

    egui::Window::new(title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(body);
            ui.add_space(8.0);
            dialog_footer(ui, |ui| {
                if ui.button(cancel_label).clicked() {
                    cancelled = true;
                }
                if ui
                    .button(
                        egui::RichText::new(confirm_label)
                            .color(rack_ui::theme_tokens(ctx).danger),
                    )
                    .clicked()
                {
                    confirmed = true;
                }
            });
        });

    if confirmed {
        DestructiveConfirmOutcome::Confirmed
    } else if cancelled || !open {
        DestructiveConfirmOutcome::Cancelled
    } else {
        DestructiveConfirmOutcome::Pending
    }
}

pub(super) fn show_confirm_strip_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let count = app.pending_strip_ids.len();
    let body = format!(
        "Remove ALL metadata tags and covers from {count} file(s) immediately on disk?"
    );
    match show_destructive_confirm_dialog(
        ctx,
        "Confirm Strip All Tags",
        &body,
        "Strip Tags",
        s.btn_cancel,
    ) {
        DestructiveConfirmOutcome::Confirmed => app.confirm_strip_all_tags(),
        DestructiveConfirmOutcome::Cancelled => {
            app.pending_strip_ids.clear();
            app.dialogs.active = ActiveDialog::None;
        }
        DestructiveConfirmOutcome::Pending => {}
    }
}

pub(super) fn show_confirm_delete_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let count = app.pending_delete_ids.len();
    let body = format!("{count} file(s): {}", s.dlg_confirm_delete_body);
    match show_destructive_confirm_dialog(
        ctx,
        s.dlg_confirm_delete_title,
        &body,
        s.dlg_delete_confirm_btn,
        s.btn_cancel,
    ) {
        DestructiveConfirmOutcome::Confirmed => app.confirm_delete_tracks(),
        DestructiveConfirmOutcome::Cancelled => {
            app.pending_delete_ids.clear();
            app.dialogs.active = ActiveDialog::None;
        }
        DestructiveConfirmOutcome::Pending => {}
    }
}

pub(super) fn show_confirm_close_dialog(app: &mut KrateApp, ctx: &egui::Context) {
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
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui.button(s.dlg_discard_and_quit).clicked() {
                    discard_and_close = true;
                }
                if ui.button(s.dlg_save_and_quit).clicked() {
                    save_and_close = true;
                }
            });
        });

    if save_and_close {
        app.pending_close_after_save = true;
        app.save_dirty_tracks(false);
        app.dialogs.active = ActiveDialog::None;
    } else if discard_and_close {
        app.discard_current_workspace_drafts();
        app.allow_close = true;
        app.dialogs.active = ActiveDialog::None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

pub(super) fn show_prompt_save_tag_panel_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut choice: Option<bool> = None; // Some(true) = Yes, Some(false) = No
    let mut cancel_nav = false;

    egui::Modal::new(egui::Id::unique("prompt_save_tag_panel_modal"))
        .backdrop_color(egui::Color32::from_black_alpha(110))
        .show(ctx, |ui| {
            ui.set_min_width(280.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.strong(s.dlg_confirm_close_title);
                ui.label(s.dlg_save_changes_prompt);
                ui.add_space(2.0);
                dialog_footer(ui, |ui| {
                    if ui.button(s.btn_no).clicked() {
                        choice = Some(false);
                    }
                    let yes_btn = ui.button(s.btn_yes);
                    if yes_btn.clicked() {
                        choice = Some(true);
                    }
                });
            });
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Enter)) && choice.is_none() {
        choice = Some(true);
    } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && choice.is_none() {
        cancel_nav = true;
    }

    match choice {
        Some(true) => {
            app.pending_after_save_action = app.pending_selection_action.take();
            app.dialogs.active = ActiveDialog::None;
            app.save_dirty_tracks(false);
        }
        Some(false) => {
            app.discard_unsaved_tag_panel_edits();
            app.dialogs.active = ActiveDialog::None;
            if let Some(act) = app.pending_selection_action.take() {
                app.execute_pending_selection_action(act);
            }
        }
        None if cancel_nav => {
            app.pending_selection_action = None;
            app.dialogs.active = ActiveDialog::None;
        }
        None => {}
    }
}

pub(super) fn show_info_notice_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let Some((title, body)) = app.dialogs.info_notice.clone() else {
        app.dialogs.active = ActiveDialog::None;
        return;
    };
    let mut open = true;
    let mut close = false;
    egui::Window::new(title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(body);
            ui.add_space(8.0);
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_ok).clicked() {
                    close = true;
                }
            });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if close || !open {
        app.dialogs.info_notice = None;
        app.dialogs.active = ActiveDialog::None;
    }
}

