use eframe::egui;

use crate::core::actions::preview_action_group;
use crate::core::i18n::Strings;
use crate::ui::KrateApp;
use crate::ui::dialogs::{dialog_footer, dialog_scroll_box, dialog_shell};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;

use super::action_editor::{ActionEditorEvent, PatternFieldCtx, render_batch_action_editor};
use super::registry::{QuickActionChoice, default_action_for_choice};

pub(super) fn show_group_editor_modal(app: &mut KrateApp, s: &Strings, ctx: &egui::Context) {
    let mut modal_open = true;
    let mut save_group = false;
    let mut cancel_group = false;
    let title = if app.dialogs.batch.draft.draft_group_name.trim().is_empty() {
        "Actions".to_string()
    } else {
        format!("Actions — {}", app.dialogs.batch.draft.draft_group_name.trim())
    };

    let can_save = !app.dialogs.batch.draft.draft_group_name.trim().is_empty()
        && !app.dialogs.batch.draft.draft_group_actions.is_empty();

    dialog_shell(
        ctx,
        app,
        "action_group_editor_modal_v3",
        title,
        &mut modal_open,
        [500.0, 340.0],
        [380.0, 260.0],
        |_, ui| {
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    cancel_group = true;
                }
                if ui.add_enabled(can_save, egui::Button::new("OK")).clicked() {
                    save_group = true;
                }
            });
        },
        |app, ui| {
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

            let list_h = (ui.available_height() - 2.0).max(140.0);
            let frame_outer_w = (ui.available_width() - 36.0).max(240.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(frame_outer_w, list_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            let iw = ui.available_width();
                            let ih = ui.available_height().max(120.0);
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_min_size(egui::vec2(iw, ih));
                                krate_scroll_vertical_fill(ui, "group_steps_list", ih, |ui| {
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
        },
    );

    if save_group {
        app.save_action_group_draft();
    } else if cancel_group || !modal_open {
        app.dialogs.batch.draft.cancel_group_draft();
    }
}

pub(super) fn show_select_action_type_modal(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut modal_open = true;
    let mut confirmed = false;
    let mut cancelled = false;

    dialog_shell(
        ctx,
        &mut (&mut *app, &mut confirmed, &mut cancelled),
        "select_action_type_modal_v3",
        "Select action type",
        &mut modal_open,
        [320.0, 340.0],
        [260.0, 260.0],
        |(_, confirmed, cancelled), ui| {
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    **cancelled = true;
                }
                if ui.button("OK").clicked() {
                    **confirmed = true;
                }
            });
        },
        |(app, confirmed, _), ui| {
            dialog_scroll_box(ui, "select_action_type_scroll", |ui| {
                for (idx, choice) in QuickActionChoice::ALL.iter().enumerate() {
                    let selected = app.dialogs.batch.draft.new_step_choice_idx == idx;
                    let resp = ui.selectable_label(selected, choice.label());
                    if resp.clicked() {
                        app.dialogs.batch.draft.new_step_choice_idx = idx;
                    }
                    if resp.double_clicked() {
                        app.dialogs.batch.draft.new_step_choice_idx = idx;
                        **confirmed = true;
                    }
                }
            });
        },
    );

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

pub(super) fn show_step_editor_modal(app: &mut KrateApp, s: &Strings, ctx: &egui::Context) {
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

    dialog_shell(
        ctx,
        app,
        "action_step_editor_modal_v3",
        format!("Action #{step_num}"),
        &mut modal_open,
        [520.0, 310.0],
        [400.0, 220.0],
        |_, ui| {
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    cancel_step = true;
                }
                if ui.button("OK").clicked() {
                    commit_step = true;
                }
            });
        },
        |app, ui| {
            if let Some(step_draft) = app.dialogs.batch.draft.editing_step_draft.as_mut() {
                let editor_event = render_batch_action_editor(
                    ui,
                    s,
                    "modal_step",
                    step_draft,
                    &mut app.dialogs.batch.draft.editing_step_custom_target,
                    &app.definitions.export_templates,
                    Some(PatternFieldCtx {
                        history: &app.settings.history.pattern_history,
                        favorites: &mut app.settings.presets.favorite_patterns,
                    }),
                );
                if let Some(ActionEditorEvent::BrowseImportTextFile) = editor_event
                    && let crate::core::actions::BatchAction::ImportTextFile { file_pattern, .. } =
                        step_draft
                    && let Some(path) = crate::ui::commands::pick_text_or_lyrics_file_dialog()
                {
                    *file_pattern = path.display().to_string();
                }
            }
        },
    );

    if commit_step {
        app.dialogs.batch.draft.commit_edit_draft_step();
    } else if cancel_step || !modal_open {
        app.dialogs.batch.draft.cancel_edit_draft_step();
    }
}

pub(super) fn render_group_preview_panel(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    let Some(grp) = app
        .settings
        .presets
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
        app.dialogs.batch.group_preview.get_or_compute(cache_key.clone(), || {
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

