mod action_editor;
mod cover_editor;
mod cover_tab;
mod group_draft;
mod groups_tab;
mod registry;
mod state;

use eframe::egui;

use crate::core::actions::{ActionGroup, BatchAction, preview_batch_action};
use crate::core::i18n::Strings;
use crate::ui::dialogs::dialog_footer;
use crate::ui::scrollbar::krate_scroll_vertical;
use crate::ui::{ActiveDialog, KrateApp};

use action_editor::{PatternFieldCtx, render_batch_action_editor};
use cover_tab::show_cover_actions_tab;
use groups_tab::show_action_groups_tab;
use registry::QuickActionChoice;
use state::{CleanupOp, CoverBatchOp};

pub use state::{BatchDialogState, BatchTab};

pub fn show_quick_action(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_single = false;

    if app.dialogs.batch.tab == BatchTab::Groups {
        app.dialogs.batch.tab = BatchTab::Case;
    }
    let mut choice = QuickActionChoice::from_state(&app.dialogs.batch);

    egui::Window::new("Quick Action")
        .open(&mut open)
        .default_width(680.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("Action type:");
                egui::ComboBox::from_id_salt("quick_action_type_combo")
                    .width(260.0)
                    .selected_text(choice.label())
                    .show_ui(ui, |ui| {
                        for opt in QuickActionChoice::ALL {
                            if ui.selectable_value(&mut choice, opt, opt.label()).clicked() {
                                opt.apply_to_state(&mut app.dialogs.batch);
                            }
                        }
                    });
            });
            ui.separator();

            if app.dialogs.batch.tab == BatchTab::CoverActions {
                show_cover_actions_tab(app, s, ui);
                return;
            }
            render_single_action_tab_body(app, s, ui);
            render_single_action_preview_and_run(app, s, ui, &mut should_apply_single, false);
            if let Some(err) = &app.dialogs.batch.error {
                ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger));
            }
        });

    if should_apply_single {
        apply_current_batch_action(app, s);
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

pub fn show_batch_actions(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_single = false;
    let mut should_apply_groups: Vec<ActionGroup> = Vec::new();

    egui::Window::new(s.dlg_batch_title)
        .open(&mut open)
        .default_width(740.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Case, s.tab_case);
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Trim, s.tab_trim);
                ui.selectable_value(
                    &mut app.dialogs.batch.tab,
                    BatchTab::SimpleReplace,
                    s.tab_replace,
                );
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Regex, s.tab_regex);
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Format, s.tab_format);
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Guess, s.tab_guess);
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Codepage, "Codepage");
                ui.selectable_value(
                    &mut app.dialogs.batch.tab,
                    BatchTab::ImportText,
                    "Import Text",
                );
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Cleanup, s.tab_cleanup);
                ui.selectable_value(
                    &mut app.dialogs.batch.tab,
                    BatchTab::CoverActions,
                    s.tab_cover_actions,
                );
                ui.selectable_value(
                    &mut app.dialogs.batch.tab,
                    BatchTab::ExportPlaylist,
                    "Export / Playlist",
                );
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Groups, s.tab_groups);
            });
            ui.separator();

            if app.dialogs.batch.tab == BatchTab::Groups {
                show_action_groups_tab(app, s, ui, &mut should_apply_groups);
                return;
            }
            if app.dialogs.batch.tab == BatchTab::CoverActions {
                show_cover_actions_tab(app, s, ui);
                return;
            }

            render_single_action_tab_body(app, s, ui);
            render_single_action_preview_and_run(app, s, ui, &mut should_apply_single, true);
            if let Some(err) = &app.dialogs.batch.error {
                ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger));
            }
        });

    if should_apply_single {
        apply_current_batch_action(app, s);
    } else if !should_apply_groups.is_empty() {
        match app.execute_action_groups(&should_apply_groups) {
            Ok(total_count) => {
                app.status_message =
                    format!("Action Group(s): {total_count} field change(s) applied.");
                app.dialogs.active = ActiveDialog::None;
            }
            Err(err) => {
                tracing::warn!(error = %err, "Action group execution failed");
                app.dialogs.batch.error = Some(err);
            }
        }
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn render_single_action_tab_body(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    let tab = app.dialogs.batch.tab;
    if tab == BatchTab::Cleanup {
        let mut op = app.dialogs.batch.cleanup_op();
        let op_label = match op {
            CleanupOp::SplitField => "Split field by separator",
            CleanupOp::MergeDuplicate => "Merge duplicate fields",
            CleanupOp::RemoveDuplicate => "Remove duplicate fields",
            CleanupOp::RemoveFields => "Remove fields",
            CleanupOp::RemoveFieldsExcept => "Remove fields except",
        };
        ui.horizontal(|ui| {
            ui.label(s.lbl_cleanup_op);
            egui::ComboBox::from_id_salt("cleanup_op_combo")
                .selected_text(op_label)
                .show_ui(ui, |ui| {
                    for (variant, lbl) in [
                        (CleanupOp::SplitField, "Split field by separator"),
                        (CleanupOp::MergeDuplicate, "Merge duplicate fields"),
                        (CleanupOp::RemoveDuplicate, "Remove duplicate fields"),
                        (CleanupOp::RemoveFields, "Remove fields"),
                        (CleanupOp::RemoveFieldsExcept, "Remove fields except"),
                    ] {
                        if ui.selectable_value(&mut op, variant, lbl).clicked() {
                            app.dialogs.batch.set_cleanup_op(variant);
                        }
                    }
                });
        });
    } else if tab == BatchTab::ExportPlaylist {
        ui.horizontal(|ui| {
            ui.radio_value(
                &mut app.dialogs.batch.export_is_playlist,
                true,
                "Generate Playlists",
            );
            ui.radio_value(
                &mut app.dialogs.batch.export_is_playlist,
                false,
                "Export Metadata Step",
            );
        });
    }

    let export_templates = &app.definitions.export_templates;
    let b = &mut app.dialogs.batch;
    let custom_buf = &mut b.custom_target;
    let act: &mut BatchAction = match tab {
        BatchTab::Case => &mut b.case,
        BatchTab::Trim => &mut b.trim,
        BatchTab::SimpleReplace => &mut b.replace,
        BatchTab::Regex => &mut b.regex,
        BatchTab::Format => &mut b.format,
        BatchTab::Guess => &mut b.guess,
        BatchTab::Codepage => &mut b.codepage,
        BatchTab::ImportText => &mut b.import_text,
        BatchTab::Cleanup => &mut b.cleanup,
        BatchTab::ExportPlaylist => {
            if b.export_is_playlist {
                &mut b.playlist_step
            } else {
                &mut b.export_step
            }
        }
        BatchTab::CoverActions | BatchTab::Groups => unreachable!(),
    };

    render_batch_action_editor(
        ui,
        s,
        "single",
        act,
        custom_buf,
        export_templates,
        Some(PatternFieldCtx {
            history: &app.settings.pattern_history,
            favorites: &mut app.settings.favorite_patterns,
        }),
    );

    if tab == BatchTab::Format {
        ui.horizontal_wrapped(|ui| {
            ui.label(s.lbl_examples);
            if ui.small_button("%artist% -> Album Artist").clicked() {
                app.dialogs.batch.format = BatchAction::FormatAnyField {
                    field_name: "ALBUMARTIST".to_string(),
                    template: "%artist%".to_string(),
                    pad_track: true,
                };
            }
            if ui
                .small_button("$if(%albumartist%,%albumartist%,%artist%)")
                .clicked()
            {
                app.dialogs.batch.format = BatchAction::FormatAnyField {
                    field_name: "ALBUMARTIST".to_string(),
                    template: "$if(%albumartist%,%albumartist%,%artist%)".to_string(),
                    pad_track: true,
                };
            }
        });
    } else if tab == BatchTab::Cleanup {
        ui.add_space(4.0);
        if ui.button(s.btn_strip_all_tags).clicked() {
            app.strip_all_tags_selected();
        }
    }
}

fn render_single_action_preview_and_run(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    should_apply_single: &mut bool,
    allow_add_to_chain: bool,
) {
    ui.separator();
    let action = match app.dialogs.batch.current_batch_action() {
        Ok(a) => a,
        Err(err) => {
            ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ui.ctx()).danger));
            return;
        }
    };
    let cache_key = (app.ui_rev, action.clone());
    let (has_targets, preview_res) = {
        let ws = &app.ws;
        let (has_t, res) = app.dialogs.batch_single_preview.get_or_compute(cache_key, || {
            let targets = ws.target_tracks_for_tool();
            (!targets.is_empty(), preview_batch_action(&targets, &action))
        });
        (*has_t, res)
    };
    match preview_res {
        Ok(changes) => {
            ui.label(format!("Live preview ({} field changes):", changes.len()));
            krate_scroll_vertical(ui, "batch_preview_scroll", Some(200.0), |ui| {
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
            ui.separator();
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if allow_add_to_chain
                    && ui
                        .button(s.btn_add_to_chain)
                        .on_hover_text(s.tip_add_to_chain)
                        .clicked()
                {
                    app.dialogs.batch.draft.draft_group_actions.push(action.clone());
                    app.dialogs.batch.tab = BatchTab::Groups;
                }
                let is_export_step = matches!(
                    action,
                    BatchAction::GeneratePlaylistStep { .. } | BatchAction::ExportStep { .. }
                );
                let can_run = !changes.is_empty() || (is_export_step && has_targets);
                let btn_text = if is_export_step {
                    s.btn_apply.to_string()
                } else {
                    format!("{} ({})", s.btn_apply, changes.len())
                };
                if ui.add_enabled(can_run, egui::Button::new(btn_text)).clicked() {
                    *should_apply_single = true;
                }
            });
        }
        Err(err) => {
            ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ui.ctx()).danger));
        }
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
            app.status_message =
                format!("Batch Action: {count} field(s) updated (Ctrl+S to save).");
            app.dialogs.active = ActiveDialog::None;
        }
        Err(err) => {
            tracing::warn!(error = %err, "Batch action execution failed");
            app.dialogs.batch.error = Some(err);
        }
    }
}
