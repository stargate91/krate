use eframe::egui;

use crate::core::actions::{ActionGroup, default_action_groups, preview_action_group};
use crate::core::i18n::Strings;
use crate::ui::dialogs::{dialog_footer, dialog_window};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::ui::{ActiveDialog, KrateApp};

use super::action_editor::{PatternFieldCtx, render_batch_action_editor};
use super::registry::{QuickActionChoice, default_action_for_choice};

pub(super) fn show_action_groups_window(
    app: &mut KrateApp,
    s: &Strings,
    ctx: &egui::Context,
    open: &mut bool,
    should_apply_groups: &mut Vec<ActionGroup>,
) {
    let groups_len = app.settings.action_groups.len();
    if app.dialogs.batch.selected_group_idx >= groups_len && groups_len > 0 {
        app.dialogs.batch.selected_group_idx = groups_len - 1;
    }

    let mut close_clicked = false;
    let mut edit_idx: Option<usize> = None;

    egui::Window::new("Action groups")
        .id(egui::Id::unique("action_groups_win_v2"))
        .open(open)
        .default_size([440.0, 340.0])
        .min_size([360.0, 260.0])
        .resizable(true)
        .show(ctx, |ui| {
            let checked_count = app.settings.action_groups.iter().filter(|g| g.enabled).count();
            let status_txt = if checked_count == 0 {
                "No action group enabled".to_string()
            } else {
                format!("{checked_count} action group(s) enabled")
            };
            ui.label(
                egui::RichText::new(status_txt)
                    .strong()
                    .color(if checked_count == 0 {
                        ui.visuals().weak_text_color()
                    } else {
                        ui.visuals().strong_text_color()
                    }),
            );
            ui.add_space(4.0);

            let frame_outer_w = (ui.available_width() - 36.0).max(240.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(frame_outer_w, 240.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_min_size(egui::vec2(ui.available_width(), 220.0));
                                krate_scroll_vertical_fill(ui, "action_groups_list", 220.0, |ui| {
                                    for (idx, grp) in app.settings.action_groups.iter_mut().enumerate() {
                                        let selected = app.dialogs.batch.selected_group_idx == idx;
                                        ui.horizontal(|ui| {
                                            if ui.checkbox(&mut grp.enabled, "").changed() {
                                                app.ui_rev = app.ui_rev.wrapping_add(1);
                                            }
                                            let resp = ui.selectable_label(selected, &grp.name);
                                            if resp.clicked() {
                                                app.dialogs.batch.selected_group_idx = idx;
                                            }
                                            if resp.double_clicked() {
                                                app.dialogs.batch.selected_group_idx = idx;
                                                edit_idx = Some(idx);
                                            }
                                        });
                                    }
                                });
                            });
                        });
                    },
                );

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if small_icon_button(ui, IconKind::Plus, true)
                        .on_hover_text("New action group")
                        .clicked()
                    {
                        app.dialogs.batch.error = None;
                        app.dialogs.batch.draft.start_new_group_draft();
                    }
                    if small_icon_button(ui, IconKind::Edit, groups_len > 0)
                        .on_hover_text("Edit action group")
                        .clicked()
                    {
                        edit_idx = Some(app.dialogs.batch.selected_group_idx);
                    }
                    if small_icon_button(ui, IconKind::Duplicate, groups_len > 0)
                        .on_hover_text("Duplicate action group")
                        .clicked()
                    {
                        app.duplicate_action_group(app.dialogs.batch.selected_group_idx);
                    }
                    if small_icon_button(ui, IconKind::Clear, groups_len > 0)
                        .on_hover_text("Delete action group")
                        .clicked()
                    {
                        app.delete_action_group(app.dialogs.batch.selected_group_idx);
                    }
                    ui.add_space(10.0);
                    let sel = app.dialogs.batch.selected_group_idx;
                    if small_icon_button(ui, IconKind::ArrowUp, groups_len > 1 && sel > 0)
                        .on_hover_text("Move up")
                        .clicked()
                    {
                        app.settings.action_groups.swap(sel, sel - 1);
                        app.dialogs.batch.selected_group_idx = sel - 1;
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                    }
                    if small_icon_button(
                        ui,
                        IconKind::ArrowDown,
                        groups_len > 1 && sel + 1 < groups_len,
                    )
                    .on_hover_text("Move down")
                    .clicked()
                    {
                        app.settings.action_groups.swap(sel, sel + 1);
                        app.dialogs.batch.selected_group_idx = sel + 1;
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                    }
                });
            });

            if app.dialogs.batch.draft.group_preview_open {
                render_group_preview_panel(app, s, ui);
            }

            if let Some(err) = &app.dialogs.batch.error {
                ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger));
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.menu_button("Utils", |ui| {
                    if ui.button("Check all").clicked() {
                        for g in &mut app.settings.action_groups {
                            g.enabled = true;
                        }
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                        ui.close();
                    }
                    if ui.button("Uncheck all").clicked() {
                        for g in &mut app.settings.action_groups {
                            g.enabled = false;
                        }
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                        ui.close();
                    }
                    if ui.button("Invert selection").clicked() {
                        for g in &mut app.settings.action_groups {
                            g.enabled = !g.enabled;
                        }
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                        ui.close();
                    }
                    ui.separator();
                    let preview_lbl = if app.dialogs.batch.draft.group_preview_open {
                        "Hide Preview"
                    } else {
                        "Preview Selected"
                    };
                    if ui.button(preview_lbl).clicked() {
                        app.dialogs.batch.draft.group_preview_open =
                            !app.dialogs.batch.draft.group_preview_open;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Import JSON...").clicked() {
                        app.import_action_group_dialog();
                        ui.close();
                    }
                    if ui.button("Export JSON...").clicked() {
                        app.export_action_group_dialog();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(s.grp_defaults).clicked() {
                        app.settings.action_groups = default_action_groups();
                        app.dialogs.batch.selected_group_idx = 0;
                        app.dialogs.batch.draft.cancel_group_draft();
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                        ui.close();
                    }
                });

                dialog_footer(ui, |ui| {
                    if ui.button(s.btn_close).clicked() {
                        close_clicked = true;
                    }
                    if ui
                        .add_enabled(checked_count > 0, egui::Button::new(s.btn_apply))
                        .on_disabled_hover_text("Check one or more action groups to apply")
                        .clicked()
                    {
                        for g in &app.settings.action_groups {
                            if g.enabled {
                                should_apply_groups.push(g.clone());
                            }
                        }
                    }
                });
            });
        });

    if let Some(idx) = edit_idx
        && let Some(grp) = app.settings.action_groups.get(idx).cloned()
    {
        app.dialogs.batch.error = None;
        app.dialogs.batch.draft.start_edit_group_draft(idx, &grp);
    }

    if close_clicked {
        app.dialogs.batch.draft.cancel_group_draft();
        app.dialogs.active = ActiveDialog::None;
        return;
    }

    if app.dialogs.batch.draft.group_editor_open {
        show_group_editor_modal(app, s, ctx);
    }
    if app.dialogs.batch.draft.select_type_open {
        show_select_action_type_modal(app, ctx);
    }
    if app.dialogs.batch.draft.editing_step_idx.is_some()
        && app.dialogs.batch.draft.editing_step_draft.is_some()
    {
        show_step_editor_modal(app, s, ctx);
    }
}

fn show_group_editor_modal(app: &mut KrateApp, s: &Strings, ctx: &egui::Context) {
    let mut modal_open = true;
    let mut save_group = false;
    let mut cancel_group = false;
    let title = if app.dialogs.batch.draft.draft_group_name.trim().is_empty() {
        "Actions".to_string()
    } else {
        format!("Actions — {}", app.dialogs.batch.draft.draft_group_name.trim())
    };

    egui::Window::new(title)
        .id(egui::Id::unique("action_group_editor_modal_v2"))
        .open(&mut modal_open)
        .default_size([500.0, 320.0])
        .min_size([380.0, 260.0])
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Name of action group:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.batch.draft.draft_group_name)
                        .desired_width(f32::INFINITY)
                        .hint_text(s.grp_new_name_hint),
                );
            });
            ui.add_space(4.0);

            let draft_len = app.dialogs.batch.draft.draft_group_actions.len();
            if app.dialogs.batch.draft.selected_step_idx >= draft_len && draft_len > 0 {
                app.dialogs.batch.draft.selected_step_idx = draft_len - 1;
            }

            let mut toggle_step: Option<(usize, bool)> = None;
            let mut begin_edit_step: Option<usize> = None;

            let frame_outer_w = (ui.available_width() - 36.0).max(240.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(frame_outer_w, 210.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_min_size(egui::vec2(ui.available_width(), 190.0));
                                krate_scroll_vertical_fill(ui, "group_steps_list", 190.0, |ui| {
                                    if draft_len == 0 {
                                        ui.label(
                                            egui::RichText::new("No actions yet. Click '+' to add an action.")
                                                .color(ui.visuals().weak_text_color()),
                                        );
                                    }
                                    for (i, act) in app.dialogs.batch.draft.draft_group_actions.iter().enumerate()
                                    {
                                        let mut step_enabled =
                                            !app.dialogs.batch.draft.draft_disabled_steps.contains(&i);
                                        let selected = app.dialogs.batch.draft.selected_step_idx == i;
                                        ui.horizontal(|ui| {
                                            if ui.checkbox(&mut step_enabled, "").changed() {
                                                toggle_step = Some((i, step_enabled));
                                            }
                                            let desc = s.describe_action(act);
                                            let lbl = if step_enabled {
                                                egui::RichText::new(desc)
                                            } else {
                                                egui::RichText::new(desc)
                                                    .strikethrough()
                                                    .color(ui.visuals().weak_text_color())
                                            };
                                            let resp = ui.selectable_label(selected, lbl);
                                            if resp.clicked() {
                                                app.dialogs.batch.draft.selected_step_idx = i;
                                            }
                                            if resp.double_clicked() {
                                                begin_edit_step = Some(i);
                                            }
                                        });
                                    }
                                });
                            });
                        });
                    },
                );

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let sel = app.dialogs.batch.draft.selected_step_idx;
                    if small_icon_button(ui, IconKind::Plus, true)
                        .on_hover_text("Add action")
                        .clicked()
                    {
                        app.dialogs.batch.draft.select_type_open = true;
                    }
                    if small_icon_button(ui, IconKind::Edit, draft_len > 0)
                        .on_hover_text("Edit action")
                        .clicked()
                    {
                        begin_edit_step = Some(sel);
                    }
                    if small_icon_button(ui, IconKind::Duplicate, draft_len > 0)
                        .on_hover_text("Duplicate action")
                        .clicked()
                    {
                        app.dialogs.batch.draft.duplicate_draft_step(sel);
                    }
                    if small_icon_button(ui, IconKind::Clear, draft_len > 0)
                        .on_hover_text("Remove action")
                        .clicked()
                    {
                        app.dialogs.batch.draft.remove_draft_step(sel);
                    }
                    ui.add_space(10.0);
                    if small_icon_button(ui, IconKind::ArrowUp, draft_len > 1 && sel > 0)
                        .on_hover_text("Move action up")
                        .clicked()
                    {
                        app.dialogs.batch.draft.swap_draft_steps(sel, sel - 1);
                    }
                    if small_icon_button(
                        ui,
                        IconKind::ArrowDown,
                        draft_len > 1 && sel + 1 < draft_len,
                    )
                    .on_hover_text("Move action down")
                    .clicked()
                    {
                        app.dialogs.batch.draft.swap_draft_steps(sel, sel + 1);
                    }
                });
            });

            if let Some((idx, enabled)) = toggle_step {
                app.dialogs.batch.draft.toggle_draft_step_enabled(idx, enabled);
            }
            if let Some(idx) = begin_edit_step {
                app.dialogs.batch.draft.begin_edit_draft_step(idx);
            }

            ui.separator();
            let can_save = !app.dialogs.batch.draft.draft_group_name.trim().is_empty()
                && !app.dialogs.batch.draft.draft_group_actions.is_empty();
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    cancel_group = true;
                }
                if ui.add_enabled(can_save, egui::Button::new("OK")).clicked() {
                    save_group = true;
                }
            });
        });

    if save_group {
        app.save_action_group_draft();
    } else if cancel_group || !modal_open {
        app.dialogs.batch.draft.cancel_group_draft();
    }
}

fn show_select_action_type_modal(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut modal_open = true;
    let mut confirmed = false;
    let mut cancelled = false;

    dialog_window(
        ctx,
        "select_action_type_modal_v2",
        "Select action type",
        &mut modal_open,
        [320.0, 340.0],
        [260.0, 260.0],
    )
    .show(ctx, |ui| {
        let list_w = ui.available_width();
        let list_h = (ui.available_height() - 40.0).max(200.0);
        ui.allocate_ui_with_layout(
            egui::vec2(list_w, list_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let iw = ui.available_width();
                    let ih = ui.available_height().max(180.0);
                    ui.set_min_size(egui::vec2(iw, ih));
                    krate_scroll_vertical_fill(ui, "select_action_type_scroll", ih, |ui| {
                        for (idx, choice) in QuickActionChoice::ALL.iter().enumerate() {
                            let selected = app.dialogs.batch.draft.new_step_choice_idx == idx;
                            let resp = ui.selectable_label(selected, choice.label());
                            if resp.clicked() {
                                app.dialogs.batch.draft.new_step_choice_idx = idx;
                            }
                            if resp.double_clicked() {
                                app.dialogs.batch.draft.new_step_choice_idx = idx;
                                confirmed = true;
                            }
                        }
                    });
                });
            },
        );
        ui.separator();
        dialog_footer(ui, |ui| {
            if ui.button(s.btn_cancel).clicked() {
                cancelled = true;
            }
            if ui.button("OK").clicked() {
                confirmed = true;
            }
        });
    });

    if confirmed {
        let choice = QuickActionChoice::ALL
            .get(app.dialogs.batch.draft.new_step_choice_idx)
            .copied()
            .unwrap_or(QuickActionChoice::CaseConversion);
        app.dialogs
            .batch
            .draft
            .add_draft_step(default_action_for_choice(choice));
        app.dialogs.batch.draft.select_type_open = false;
    } else if cancelled || !modal_open {
        app.dialogs.batch.draft.select_type_open = false;
    }
}

fn show_step_editor_modal(app: &mut KrateApp, s: &Strings, ctx: &egui::Context) {
    let mut modal_open = true;
    let mut commit_step = false;
    let mut cancel_step = false;
    let step_num = app
        .dialogs
        .batch
        .draft
        .editing_step_idx
        .map(|i| i + 1)
        .unwrap_or(1);

    dialog_window(
        ctx,
        "action_step_editor_modal_v2",
        format!("Action #{step_num}"),
        &mut modal_open,
        [520.0, 310.0],
        [400.0, 220.0],
    )
    .show(ctx, |ui| {
            if let Some(step_draft) = app.dialogs.batch.draft.editing_step_draft.as_mut() {
                render_batch_action_editor(
                    ui,
                    s,
                    "modal_step",
                    step_draft,
                    &mut app.dialogs.batch.draft.editing_step_custom_target,
                    &app.definitions.export_templates,
                    Some(PatternFieldCtx {
                        history: &app.settings.pattern_history,
                        favorites: &mut app.settings.favorite_patterns,
                    }),
                );
            }
            ui.separator();
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    cancel_step = true;
                }
                if ui.button("OK").clicked() {
                    commit_step = true;
                }
            });
        });

    if commit_step {
        app.dialogs.batch.draft.commit_edit_draft_step();
    } else if cancel_step || !modal_open {
        app.dialogs.batch.draft.cancel_edit_draft_step();
    }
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
            let prev_w = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(prev_w, 150.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let iw = ui.available_width();
                        let ih = ui.available_height().max(130.0);
                        ui.set_min_size(egui::vec2(iw, ih));
                        krate_scroll_vertical_fill(ui, "group_preview_scroll", ih, |ui| {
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
                    });
                },
            );
        }
        Err(err) => {
            ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ui.ctx()).danger));
        }
    }
}
