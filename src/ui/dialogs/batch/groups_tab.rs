use eframe::egui;

use crate::core::actions::{ActionGroup, default_action_groups, preview_action_group};
use crate::core::i18n::Strings;
use crate::ui::{ActiveDialog, KrateApp};
use crate::ui::dialogs::dialog_footer;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical;

use super::action_editor::{PatternFieldCtx, render_batch_action_editor};
use super::registry::{QuickActionChoice, default_action_for_choice};

pub(super) fn show_action_groups_tab(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    should_apply_groups: &mut Vec<ActionGroup>,
) {
    let groups_len = app.settings.action_groups.len();
    if app.dialogs.batch.selected_group_idx >= groups_len && groups_len > 0 {
        app.dialogs.batch.selected_group_idx = groups_len - 1;
    }

    ui.columns(2, |cols| {
        render_groups_list_column(app, s, &mut cols[0], should_apply_groups);
        render_group_steps_builder_column(app, s, &mut cols[1]);
    });

    if app.dialogs.batch.draft.group_preview_open {
        render_group_preview_panel(app, s, ui);
    }

    if let Some(err) = &app.dialogs.batch.error {
        ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ui.ctx()).danger));
    }

    ui.separator();
    dialog_footer(ui, |ui| {
        if ui.button(s.btn_close).clicked() {
            app.dialogs.active = ActiveDialog::None;
        }
    });
}

fn render_groups_list_column(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    should_apply_groups: &mut Vec<ActionGroup>,
) {
    let groups_len = app.settings.action_groups.len();

    ui.strong(s.grp_saved_chains);
    krate_scroll_vertical(ui, "action_groups_list", Some(210.0), |ui| {
            for (idx, grp) in app.settings.action_groups.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut grp.enabled, "");
                    if ui
                        .selectable_label(app.dialogs.batch.selected_group_idx == idx, &grp.name)
                        .clicked()
                    {
                        app.dialogs.batch.selected_group_idx = idx;
                    }
                });
            }
        });

    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(groups_len > 0, egui::Button::new(s.grp_run))
            .clicked()
        {
            should_apply_groups
                .push(app.settings.action_groups[app.dialogs.batch.selected_group_idx].clone());
        }
        let checked_count = app.settings.action_groups.iter().filter(|g| g.enabled).count();
        if ui
            .add_enabled(
                checked_count > 0,
                egui::Button::new(format!("Run Checked ({checked_count})")),
            )
            .clicked()
        {
            for g in &app.settings.action_groups {
                if g.enabled {
                    should_apply_groups.push(g.clone());
                }
            }
        }
        if ui.small_button("New +").clicked() {
            app.dialogs.batch.draft.start_new_group_draft();
        }
        if ui
            .add_enabled(groups_len > 0, egui::Button::new("Edit"))
            .clicked()
        {
            let idx = app.dialogs.batch.selected_group_idx;
            let grp = &app.settings.action_groups[idx];
            app.dialogs.batch.draft.start_edit_group_draft(idx, grp);
        }
        if ui
            .add_enabled(groups_len > 0, egui::Button::new("Duplicate"))
            .clicked()
        {
            app.duplicate_action_group(app.dialogs.batch.selected_group_idx);
        }
        if small_icon_button(
            ui,
            IconKind::ArrowUp,
            groups_len > 1 && app.dialogs.batch.selected_group_idx > 0,
        )
        .on_hover_text("Move group up")
        .clicked()
        {
            let idx = app.dialogs.batch.selected_group_idx;
            app.settings.action_groups.swap(idx, idx - 1);
            app.dialogs.batch.selected_group_idx = idx - 1;
        }
        if small_icon_button(
            ui,
            IconKind::ArrowDown,
            groups_len > 1 && app.dialogs.batch.selected_group_idx + 1 < groups_len,
        )
        .on_hover_text("Move group down")
        .clicked()
        {
            let idx = app.dialogs.batch.selected_group_idx;
            app.settings.action_groups.swap(idx, idx + 1);
            app.dialogs.batch.selected_group_idx = idx + 1;
        }
        ui.menu_button("Utils", |ui| {
            if ui.button("Check all").clicked() {
                for g in &mut app.settings.action_groups {
                    g.enabled = true;
                }
                ui.close();
            }
            if ui.button("Uncheck all").clicked() {
                for g in &mut app.settings.action_groups {
                    g.enabled = false;
                }
                ui.close();
            }
            if ui.button("Invert selection").clicked() {
                for g in &mut app.settings.action_groups {
                    g.enabled = !g.enabled;
                }
                ui.close();
            }
            ui.separator();
            if ui.button(s.grp_defaults).clicked() {
                app.settings.action_groups = default_action_groups();
                app.dialogs.batch.selected_group_idx = 0;
                app.dialogs.batch.draft.editing_group_idx = None;
                ui.close();
            }
        });
        if ui
            .add_enabled(groups_len > 1, egui::Button::new(s.grp_delete))
            .clicked()
        {
            app.delete_action_group(app.dialogs.batch.selected_group_idx);
        }
        if ui.small_button("Preview Group").clicked() {
            app.dialogs.batch.draft.group_preview_open =
                !app.dialogs.batch.draft.group_preview_open;
        }
        if ui.small_button("Export JSON...").clicked() {
            app.export_action_group_dialog();
        }
        if ui.small_button("Import JSON...").clicked() {
            app.import_action_group_dialog();
        }
    });
}

fn render_group_steps_builder_column(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    ui.strong(s.grp_steps_builder);
    if let Some(grp) = app
        .settings
        .action_groups
        .get(app.dialogs.batch.selected_group_idx)
    {
        ui.label(egui::RichText::new(s.grp_selected_steps).small());
        for (i, act) in grp.actions.iter().enumerate() {
            ui.label(format!("{}. {}", i + 1, s.describe_action(act)));
        }
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(s.grp_draft_steps).small());
        ui.menu_button("+ Add action", |ui| {
            for choice in QuickActionChoice::ALL {
                if ui.button(choice.label()).clicked() {
                    app.dialogs
                        .batch
                        .draft
                        .add_draft_step(default_action_for_choice(choice));
                    ui.close();
                }
            }
        });
    });

    let mut remove_draft_idx: Option<usize> = None;
    let mut dup_draft_idx: Option<usize> = None;
    let mut swap_draft: Option<(usize, usize)> = None;
    let mut start_edit_step: Option<usize> = None;
    let mut toggle_step: Option<(usize, bool)> = None;
    let draft_len = app.dialogs.batch.draft.draft_group_actions.len();
    for (i, act) in app.dialogs.batch.draft.draft_group_actions.iter().enumerate() {
        let mut step_enabled = !app.dialogs.batch.draft.draft_disabled_steps.contains(&i);
        ui.horizontal(|ui| {
            if ui.checkbox(&mut step_enabled, "").changed() {
                toggle_step = Some((i, step_enabled));
            }
            let lbl_text = format!("{}. {}", i + 1, s.describe_action(act));
            if step_enabled {
                ui.label(lbl_text);
            } else {
                ui.label(
                    egui::RichText::new(lbl_text)
                        .strikethrough()
                        .color(ui.visuals().weak_text_color()),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_icon_button(ui, IconKind::Clear, true).clicked() {
                    remove_draft_idx = Some(i);
                }
                if ui.small_button("Dup").on_hover_text("Duplicate step").clicked() {
                    dup_draft_idx = Some(i);
                }
                if ui.small_button("Edit").clicked() {
                    start_edit_step = Some(i);
                }
                if small_icon_button(ui, IconKind::ArrowDown, i + 1 < draft_len).clicked() {
                    swap_draft = Some((i, i + 1));
                }
                if small_icon_button(ui, IconKind::ArrowUp, i > 0).clicked() {
                    swap_draft = Some((i, i - 1));
                }
            });
        });
    }
    if let Some((idx, enabled)) = toggle_step {
        app.dialogs
            .batch
            .draft
            .toggle_draft_step_enabled(idx, enabled);
    }
    if let Some(idx) = dup_draft_idx {
        app.dialogs.batch.draft.duplicate_draft_step(idx);
    }
    if let Some(idx) = start_edit_step {
        app.dialogs.batch.draft.begin_edit_draft_step(idx);
    }
    if let Some((a, b)) = swap_draft {
        app.dialogs.batch.draft.swap_draft_steps(a, b);
    }
    if let Some(idx) = remove_draft_idx {
        app.dialogs.batch.draft.remove_draft_step(idx);
    }

    if let (Some(step_idx), Some(step_draft)) = (
        app.dialogs.batch.draft.editing_step_idx,
        app.dialogs.batch.draft.editing_step_draft.as_mut(),
    ) {
        let mut commit_step = false;
        let mut cancel_step = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong(format!("Edit Step #{}", step_idx + 1));
            render_batch_action_editor(
                ui,
                s,
                "inline_step",
                step_draft,
                &mut app.dialogs.batch.draft.editing_step_custom_target,
                &app.definitions.export_templates,
                Some(PatternFieldCtx {
                    history: &app.settings.pattern_history,
                    favorites: &mut app.settings.favorite_patterns,
                }),
            );
            dialog_footer(ui, |ui| {
                if ui.small_button("Cancel").clicked() {
                    cancel_step = true;
                }
                if ui.small_button("Update Step").clicked() {
                    commit_step = true;
                }
            });
        });
        if commit_step {
            app.dialogs.batch.draft.commit_edit_draft_step();
        } else if cancel_step {
            app.dialogs.batch.draft.cancel_edit_draft_step();
        }
    }

    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.batch.draft.draft_group_name)
                .desired_width(160.0)
                .hint_text(s.grp_new_name_hint),
        );
        let can_save = !app.dialogs.batch.draft.draft_group_name.trim().is_empty()
            && !app.dialogs.batch.draft.draft_group_actions.is_empty();
        let btn_lbl = if app.dialogs.batch.draft.editing_group_idx.is_some() {
            "Update Group"
        } else {
            s.grp_save_btn
        };
        if ui.add_enabled(can_save, egui::Button::new(btn_lbl)).clicked() {
            app.save_action_group_draft();
        }
        if app.dialogs.batch.draft.editing_group_idx.is_some() && ui.small_button("Cancel").clicked() {
            app.dialogs.batch.draft.cancel_group_draft();
        }
    });
}

fn render_group_preview_panel(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    let Some(grp) = app
        .settings
        .action_groups
        .get(app.dialogs.batch.selected_group_idx)
        .cloned()
    else {
        return;
    };
    ui.separator();
    let grp_name = grp.name.clone();
    let cache_key = (app.ui_rev, grp);
    let preview_res = {
        let ws = &app.ws;
        let grp_ref = &cache_key.1;
        app.dialogs.batch_group_preview.get_or_compute(cache_key.clone(), || {
            let targets = ws.target_tracks_for_tool();
            preview_action_group(&targets, grp_ref)
        })
    };
    match preview_res {
        Ok(changes) => {
            ui.label(format!(
                "Group '{grp_name}' preview ({} net field changes):",
                changes.len()
            ));
            krate_scroll_vertical(ui, "group_preview_scroll", Some(140.0), |ui| {
                    egui::Grid::new("group_preview_grid")
                        .striped(true)
                        .num_columns(4)
                        .show(ui, |ui| {
                            ui.strong(s.col_file);
                            ui.strong(s.col_field);
                            ui.strong(s.col_old);
                            ui.strong(s.col_new);
                            ui.end_row();
                            for ch in changes.iter().take(100) {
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
        Err(err) => {
            ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ui.ctx()).danger));
        }
    }
}
