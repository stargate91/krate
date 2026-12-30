use eframe::egui;

use crate::core::actions::{ActionGroup, default_action_groups};
use crate::core::i18n::Strings;
use crate::ui::dialogs::{dialog_footer, dialog_shell};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::ui::{ActiveDialog, KrateApp};

use super::group_modals::{
    render_group_preview_panel, show_group_editor_modal, show_select_action_type_modal,
    show_step_editor_modal,
};

pub(super) fn show_action_groups_window(
    app: &mut KrateApp,
    s: &Strings,
    ctx: &egui::Context,
    open: &mut bool,
    should_apply_groups: &mut Vec<ActionGroup>,
) {
    let groups_len = app.settings.presets.action_groups.len();
    if app.dialogs.batch.selected_group_idx >= groups_len && groups_len > 0 {
        app.dialogs.batch.selected_group_idx = groups_len - 1;
    }

    let mut close_clicked = false;
    let mut edit_idx: Option<usize> = None;
    let checked_count = app
        .settings
        .presets
        .action_groups
        .iter()
        .filter(|g| g.enabled)
        .count();

    dialog_shell(
        ctx,
        &mut (&mut *app, should_apply_groups, &mut close_clicked, &mut edit_idx),
        "action_groups_win_v3",
        "Action groups",
        open,
        [460.0, 380.0],
        [380.0, 280.0],
        |(app, should_apply_groups, close_clicked, _), ui| {
            if let Some(err) = &app.dialogs.batch.error {
                ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger));
            }
            ui.horizontal(|ui| {
                ui.menu_button("Utils", |ui| {
                    if ui.button("Check all").clicked() {
                        for g in &mut app.settings.presets.action_groups {
                            g.enabled = true;
                        }
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                        ui.close();
                    }
                    if ui.button("Uncheck all").clicked() {
                        for g in &mut app.settings.presets.action_groups {
                            g.enabled = false;
                        }
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                        ui.close();
                    }
                    if ui.button("Invert selection").clicked() {
                        for g in &mut app.settings.presets.action_groups {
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
                        app.settings.presets.action_groups = default_action_groups();
                        app.dialogs.batch.selected_group_idx = 0;
                        app.dialogs.batch.draft.cancel_group_draft();
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                        ui.close();
                    }
                });

                dialog_footer(ui, |ui| {
                    if ui.button(s.btn_close).clicked() {
                        **close_clicked = true;
                    }
                    if ui
                        .add_enabled(checked_count > 0, egui::Button::new(s.btn_apply))
                        .on_disabled_hover_text("Check one or more action groups to apply")
                        .clicked()
                    {
                        for g in &app.settings.presets.action_groups {
                            if g.enabled {
                                should_apply_groups.push(g.clone());
                            }
                        }
                    }
                });
            });
        },
        |(app, _, _, edit_idx), ui| {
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

            if app.dialogs.batch.draft.group_preview_open {
                egui::Panel::bottom("action_groups_preview_panel")
                    .frame(egui::Frame::NONE)
                    .show_separator_line(false)
                    .show(ui, |ui| {
                        render_group_preview_panel(app, s, ui);
                    });
            }

            let list_h = (ui.available_height() - 2.0).max(120.0);
            let frame_outer_w = (ui.available_width() - 36.0).max(240.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(frame_outer_w, list_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            let iw = ui.available_width();
                            let ih = ui.available_height().max(100.0);
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_min_size(egui::vec2(iw, ih));
                                krate_scroll_vertical_fill(ui, "action_groups_list", ih, |ui| {
                                    for (idx, grp) in app.settings.presets.action_groups.iter_mut().enumerate() {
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
                                                **edit_idx = Some(idx);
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
                        **edit_idx = Some(app.dialogs.batch.selected_group_idx);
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
                        app.settings.presets.action_groups.swap(sel, sel - 1);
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
                        app.settings.presets.action_groups.swap(sel, sel + 1);
                        app.dialogs.batch.selected_group_idx = sel + 1;
                        app.ui_rev = app.ui_rev.wrapping_add(1);
                    }
                });
            });
        },
    );

    if let Some(idx) = edit_idx
        && let Some(grp) = app.settings.presets.action_groups.get(idx).cloned()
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
