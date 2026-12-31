use eframe::egui;

use crate::core::actions::{BatchAction, preview_batch_action};
use crate::core::i18n::Strings;
use crate::core::model::Track;
use crate::ui::dialogs::{dialog_bottom_panel, dialog_scroll_box, dialog_window};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use super::action_editor::{
    ActionEditorEvent, PatternFieldCtx, form_control_width, render_batch_action_editor,
};
use super::registry::QuickActionChoice;

pub fn show_quick_action(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;
    let mut close_clicked = false;
    let mut choice = app.dialogs.batch.active_choice;
    let expanded_now = app.dialogs.batch.preview_expanded && !choice.is_cover();
    let compact_w: f32 = 500.0;

    if expanded_now {
        dialog_window(
            ctx,
            "quick_action_v3_expanded",
            "Quick Action",
            &mut open,
            [700.0, 480.0],
            [520.0, 340.0],
        )
        .show(ctx, |ui| {
            render_quick_action_contents(
                app,
                s,
                ctx,
                &mut choice,
                true,
                &mut should_apply,
                &mut close_clicked,
                ui,
            );
        });
    } else {
        let screen = ctx.content_rect();
        let w = compact_w.min(screen.width() * 0.92);
        let default_pos = egui::pos2(screen.center().x - w * 0.5, screen.center().y - 130.0);
        egui::Window::new("Quick Action")
            .id(egui::Id::unique("quick_action_v3_compact"))
            .open(&mut open)
            .default_pos(default_pos)
            .auto_sized()
            .collapsible(false)
            .show(ctx, |ui| {
                ui.set_min_width(w);
                ui.set_max_width(w);
                render_quick_action_contents(
                    app,
                    s,
                    ctx,
                    &mut choice,
                    false,
                    &mut should_apply,
                    &mut close_clicked,
                    ui,
                );
            });
    }

    if should_apply {
        if choice.is_cover() {
            if let Some(cover_act) = app.dialogs.batch.current_cover_action() {
                let targets: Vec<Track> =
                    app.ws.target_tracks_for_tool().into_iter().cloned().collect();
                if !targets.is_empty() {
                    let before = app.capture_disk_before_for_tracks(&targets);
                    app.pending_cover_save_label = Some(("Cover batch action".to_string(), before));
                    app.worker_status
                        .begin_io("Applying cover action...", targets.len(), false);
                    app.worker.send(WorkerCommand::RunCoverBatch {
                        tracks: targets,
                        action: cover_act,
                    });
                    app.status_message = "Running cover batch action...".to_string();
                }
            }
            app.dialogs.batch.preview_expanded = false;
            app.dialogs.active = ActiveDialog::None;
        } else {
            apply_current_batch_action(app, s);
        }
    } else if !open || close_clicked {
        app.dialogs.batch.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_quick_action_contents(
    app: &mut KrateApp,
    s: &Strings,
    ctx: &egui::Context,
    choice: &mut QuickActionChoice,
    expanded_now: bool,
    should_apply: &mut bool,
    close_clicked: &mut bool,
    ui: &mut egui::Ui,
) {
    let ctrl_w = form_control_width(ui);
    egui::Grid::new("quick_action_type_grid")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label("Action type:");
            egui::ComboBox::from_id_salt("quick_action_type_combo")
                .width(ctrl_w)
                .selected_text(choice.label())
                .show_ui(ui, |ui| {
                    for opt in QuickActionChoice::ALL {
                        if ui.selectable_value(choice, opt, opt.label()).clicked() {
                            app.dialogs.batch.select_choice(opt);
                            app.dialogs.batch.error = None;
                        }
                    }
                });
            ui.end_row();
        });
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);

    {
        let export_templates = &app.definitions.export_templates;
        let b = &mut app.dialogs.batch;
        let mut act = b.active_action().clone();
        let editor_event = render_batch_action_editor(
            ui,
            s,
            "single",
            &mut act,
            &mut b.custom_target,
            export_templates,
            Some(PatternFieldCtx {
                history: &app.settings.history.pattern_history,
                favorites: &mut app.settings.presets.favorite_patterns,
            }),
        );
        if let Some(ActionEditorEvent::BrowseImportTextFile) = editor_event
            && let BatchAction::ImportTextFile { file_pattern, .. } = &mut act
            && let Some(path) = crate::ui::commands::pick_text_or_lyrics_file_dialog()
        {
            *file_pattern = path.display().to_string();
        }
        b.set_active_action(act);
    }

    if choice.is_cover() {
        let target_count = app.ws.target_tracks_for_tool().len();
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!("Target tracks: {target_count} file(s)"))
                .small()
                .color(ui.visuals().weak_text_color()),
        );
        render_stationary_footer(
            ui,
            s,
            false,
            &mut app.dialogs.batch.preview_expanded,
            false,
            target_count > 0,
            s.btn_ok,
            should_apply,
            close_clicked,
        );
        return;
    }

    let action = match app.dialogs.batch.current_batch_action() {
        Ok(a) => a,
        Err(err) => {
            ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger));
            render_stationary_footer(
                ui,
                s,
                expanded_now,
                &mut app.dialogs.batch.preview_expanded,
                false,
                false,
                s.btn_ok,
                should_apply,
                close_clicked,
            );
            return;
        }
    };

    let cache_key = (app.ui_rev, action.clone());
    let (has_targets, preview_res) = {
        let ws = &app.ws;
        let (has_t, res) = app
            .dialogs
            .batch
            .single_preview
            .get_or_compute(cache_key, || {
                let targets = ws.target_tracks_for_tool();
                (!targets.is_empty(), preview_batch_action(&targets, &action))
            });
        (*has_t, res.clone())
    };

    let is_export_step = matches!(
        action,
        BatchAction::GeneratePlaylistStep { .. } | BatchAction::ExportStep { .. }
    );

    ui.add_space(4.0);
    let can_run = match &preview_res {
        Ok(changes) => !changes.is_empty() || (is_export_step && has_targets),
        Err(_) => false,
    };

    match &preview_res {
        Ok(changes) => {
            if let Some(first) = changes.first() {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "{}: \"{}\"  ->  \"{}\"",
                            first.field_name, first.old_value, first.new_value
                        ))
                        .small()
                        .color(ui.visuals().weak_text_color()),
                    )
                    .truncate(),
                );
            } else if is_export_step {
                ui.label(
                    egui::RichText::new("Ready to run on selected tracks.")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            } else {
                ui.label(
                    egui::RichText::new("No matching changes.")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }
        }
        Err(err) => {
            ui.label(
                egui::RichText::new(err)
                    .small()
                    .color(rack_ui::theme_tokens(ctx).danger),
            );
        }
    }

    if let Some(err) = &app.dialogs.batch.error {
        ui.label(
            egui::RichText::new(err)
                .small()
                .color(rack_ui::theme_tokens(ctx).danger),
        );
    }

    let ok_label = match &preview_res {
        Ok(changes) if !is_export_step && changes.len() > 1 => {
            format!("{} ({})", s.btn_ok, changes.len())
        }
        _ => s.btn_ok.to_string(),
    };

    render_stationary_footer(
        ui,
        s,
        expanded_now,
        &mut app.dialogs.batch.preview_expanded,
        !is_export_step && preview_res.is_ok(),
        can_run,
        &ok_label,
        should_apply,
        close_clicked,
    );

    if expanded_now && let Ok(changes) = &preview_res {
        ui.add_space(4.0);
        dialog_scroll_box(ui, "batch_preview_scroll", |ui| {
            egui::Grid::new("batch_preview_grid")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    ui.strong(s.col_file);
                    ui.strong(s.col_field);
                    ui.strong(s.col_old);
                    ui.strong(s.col_new);
                    ui.end_row();
                    for ch in changes.iter().take(150) {
                        ui.label(&ch.file_name);
                        ui.label(&ch.field_name);
                        ui.label(&ch.old_value);
                        ui.label(
                            egui::RichText::new(&ch.new_value)
                                .color(rack_ui::theme_tokens(ui.ctx()).success),
                        );
                        ui.end_row();
                    }
                });
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn render_stationary_footer(
    ui: &mut egui::Ui,
    s: &Strings,
    expanded_now: bool,
    preview_expanded: &mut bool,
    preview_available: bool,
    ok_enabled: bool,
    ok_label: &str,
    should_apply: &mut bool,
    close_clicked: &mut bool,
) {
    let draw_row = |ui: &mut egui::Ui, expanded: &mut bool, apply: &mut bool, close: &mut bool| {
        ui.horizontal(|ui| {
            let preview_lbl = if *expanded {
                "Preview ▴"
            } else {
                "Preview ▾"
            };
            if ui
                .add_enabled(preview_available, egui::Button::new(preview_lbl))
                .clicked()
            {
                *expanded = !*expanded;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(s.btn_close).clicked() {
                    *close = true;
                }
                if ui
                    .add_enabled(ok_enabled, egui::Button::new(ok_label))
                    .clicked()
                {
                    *apply = true;
                }
            });
        });
    };

    if expanded_now {
        dialog_bottom_panel(ui, "quick_action_footer_panel", |ui| {
            draw_row(ui, preview_expanded, should_apply, close_clicked);
        });
    } else {
        ui.add_space(6.0);
        ui.separator();
        draw_row(ui, preview_expanded, should_apply, close_clicked);
    }
}

fn apply_current_batch_action(app: &mut KrateApp, s: &Strings) {
    let action = match app.dialogs.batch.current_batch_action() {
        Ok(a) => a,
        Err(err) => {
            app.dialogs.batch.error = Some(err);
            return;
        }
    };
    match app.execute_single_batch_action(&action, s.hist_batch) {
        Ok(count) => {
            app.status_message = format!("Quick Action: {count} field(s) updated.");
            app.dialogs.batch.preview_expanded = false;
            app.dialogs.active = ActiveDialog::None;
        }
        Err(err) => {
            tracing::warn!(error = %err, "Batch action execution failed");
            app.dialogs.batch.error = Some(err);
        }
    }
}
