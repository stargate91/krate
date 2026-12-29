mod cells;
mod context_menu;
mod filter_bar;

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::settings::ColumnId;
use crate::ui::icons::{IconKind, icon_button};
use crate::ui::scrollbar::krate_scroll_vertical;
use crate::ui::{ActiveDialog, KrateApp};

use cells::render_dynamic_cell;
use context_menu::{
    RowContextAction, RowContextMenuData, handle_row_context_action, render_row_context_menu,
};
use filter_bar::render_filter_bar;

pub fn show_table_panel(app: &mut KrateApp, ui: &mut egui::Ui) {
    let s = app.strings();
    let mut inline_commit = false;
    let mut inline_cancel = false;

    egui::CentralPanel::default().show(ui, |ui| {
        if app.settings.show_filter_bar {
            render_filter_bar(app, s, ui);
        }

        if app.ws.tracks.is_empty() && !app.worker_status.scanning {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    if let Some(logo) = &app.app_logo_texture {
                        ui.add(egui::Image::new(logo).fit_to_exact_size(egui::vec2(84.0, 84.0)));
                        ui.add_space(16.0);
                    }
                    ui.heading(s.table_empty_heading);
                    ui.add_space(8.0);
                    ui.label(s.table_empty_body);
                    ui.add_space(12.0);
                    if icon_button(ui, IconKind::Folder, s.table_open_folder, true, false).clicked()
                    {
                        app.open_folder_dialog(false);
                    }
                });
            });
            return;
        }

        struct VisibleCol {
            col_i: usize,
            edit_field_upper: Option<String>,
        }

        let visible_cols: Vec<VisibleCol> = app
            .settings
            .column_defs
            .iter()
            .enumerate()
            .filter(|(_, c)| c.visible)
            .map(|(col_i, c)| VisibleCol {
                col_i,
                edit_field_upper: c
                    .edit_field
                    .as_deref()
                    .map(|f| f.trim().to_ascii_uppercase())
                    .filter(|f| !f.is_empty()),
            })
            .collect();

        if visible_cols.is_empty() {
            ui.label(s.table_all_cols_hidden);
            ui.horizontal(|ui| {
                if ui.button("Customize Columns...").clicked() {
                    app.dialogs.active = ActiveDialog::Columns;
                }
                if ui.button("Reset Columns").clicked() {
                    app.settings.reset_columns();
                    app.ui_rev = app.ui_rev.wrapping_add(1);
                }
            });
            return;
        }

        let row_count = app.ws.visible_indices.len();
        type RowClickInfo = (usize, u64, bool, bool, Option<usize>, Option<String>);
        let mut pressed_row: Option<RowClickInfo> = None;
        let mut released_click_row: Option<RowClickInfo> = None;
        let mut double_clicked_id: Option<u64> = None;
        let mut context_action: Option<RowContextAction> = None;
        let mut new_sort_col_idx: Option<usize> = None;

        let wants_kb = ui.ctx().egui_wants_keyboard_input();
        let (ctrl_held, shift_held, primary_pressed, primary_released, pointer_pos, arrow_move) =
            ui.ctx().input(|i| {
                let arrow = if !wants_kb && app.inline_edit.is_none() && !i.modifiers.command {
                    if i.key_pressed(egui::Key::ArrowDown) {
                        Some((1isize, i.modifiers.shift))
                    } else if i.key_pressed(egui::Key::ArrowUp) {
                        Some((-1isize, i.modifiers.shift))
                    } else {
                        None
                    }
                } else {
                    None
                };
                (
                    i.modifiers.command,
                    i.modifiers.shift,
                    i.pointer.button_pressed(egui::PointerButton::Primary),
                    i.pointer.button_released(egui::PointerButton::Primary),
                    i.pointer.interact_pos().or(i.pointer.hover_pos()),
                    arrow,
                )
            });

        if let Some((delta, shift_arrow)) = arrow_move {
            let prev_sel = (app.settings.auto_save_on_selection_change && !app.worker_status.saving)
                .then(|| app.ws.selected_ids.clone());
            if app.ws.step_selection_by(delta, shift_arrow).is_some() {
                app.last_clicked_cell = None;
                app.armed_inline_edit_cell = None;
                if let Some(prev) = prev_sel {
                    app.on_selection_changed(&prev);
                }
                app.invalidate_selection_caches();
                app.ensure_selected_covers_loaded();
                ui.ctx().request_repaint();
            }
        }

        let tokens = rack_ui::theme_tokens(ui.ctx());
        let dirty_color = tokens.warn;
        let error_color = tokens.danger;

        let mut inline_edit = app.inline_edit.take();
        let mut resized_widths: Vec<(usize, f32)> = Vec::new();
        let column_defs = &app.settings.column_defs;
        let external_tools = &app.settings.external_tools;
        let action_groups = &app.settings.action_groups;
        let web_sources = &app.definitions.web_sources;
        let last_online_provider = &app.dialogs.online.last_provider;
        let any_dirty_in_selection = app
            .ws
            .selected_ids
            .iter()
            .any(|id| app.ws.track_by_id(*id).is_some_and(|t| t.is_dirty()));
        let row_ctx_data = RowContextMenuData {
            column_defs,
            external_tools,
            action_groups,
            web_sources,
            last_online_provider,
            any_dirty_in_selection,
            is_selected: false,
        };
        let was_pressed_on_down = app.row_pressed_on_down;
        let col_count = visible_cols.len();
        let scroll_to_row = app.ws.scroll_to_vis_idx.take();
        let table_bounds = ui.available_rect_before_wrap();
        let mut header_rects: Vec<(usize, String, String, egui::Rect)> =
            Vec::with_capacity(col_count);

        let mut table = TableBuilder::new(ui)
            .id_salt("tracks_table")
            .striped(app.settings.show_grid_lines)
            .resizable(false)
            .sense(egui::Sense::click())
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center));

        if let Some(scroll_row) = scroll_to_row {
            table = table.scroll_to_row(scroll_row, None);
        }

        for (idx, vc) in visible_cols.iter().enumerate() {
            let col_def = &column_defs[vc.col_i];
            let is_last = idx + 1 == col_count;
            let col = if is_last {
                let min_w = if col_def.builtin_id == Some(ColumnId::Dirty) {
                    42.0
                } else {
                    60.0
                };
                Column::remainder().at_least(min_w).clip(true)
            } else {
                Column::exact(col_def.width.max(40.0)).clip(true)
            };
            table = table.column(col);
        }

        table
            .header(24.0, |mut header| {
                for vc in &visible_cols {
                    let col_i = vc.col_i;
                    let col_def = &column_defs[col_i];
                    let arrow = if !app.ws.manual_order_mode {
                        if let Some((pos, spec)) = app
                            .ws
                            .sort_stack
                            .iter()
                            .enumerate()
                            .find(|(_, sp)| sp.column_id == col_def.id)
                        {
                            let dir = if spec.ascending { "v" } else { "^" };
                            if app.ws.sort_stack.len() > 1 {
                                format!(" [{}{}]", pos + 1, dir)
                            } else {
                                format!(" [{dir}]")
                            }
                        } else {
                            String::new()
                        }
                    } else {
                        String::new()
                    };
                    let col_title = col_def
                        .builtin_id
                        .map(|id| s.column_label(id))
                        .unwrap_or(col_def.name.as_str());
                    let label = format!("{col_title}{arrow}");
                    let (col_rect, _) = header.col(|ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(&label).strong())
                                .selectable(false),
                        );
                    });
                    header_rects.push((col_i, col_def.id.clone(), label, col_rect));
                }
            })
            .body(|body| {
                body.rows(24.0, row_count, |mut row| {
                    let vis_idx = row.index();
                    let track_idx = app.ws.visible_indices[vis_idx];
                    let track = &app.ws.tracks[track_idx];
                    let track_id = track.id;
                    let is_selected = app.ws.selected_ids.contains(&track_id);
                    row.set_selected(is_selected);

                    let mut hovered_col_i: Option<usize> = None;
                    let mut hovered_col_field: Option<&str> = None;

                    for vc in &visible_cols {
                        let col_def = &column_defs[vc.col_i];
                        let edit_field_upper = vc.edit_field_upper.as_deref();
                        let col_resp = row.col(|ui| {
                            if let Some(edit) = inline_edit.as_mut()
                                && edit.track_id == track_id
                                && edit_field_upper == Some(edit.field_name.as_str())
                            {
                                let te = ui.add(
                                    egui::TextEdit::singleline(&mut edit.buffer)
                                        .desired_width(f32::INFINITY),
                                );
                                if edit.just_started {
                                    te.request_focus();
                                    edit.just_started = false;
                                }
                                let enter = te.lost_focus()
                                    && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
                                let esc = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
                                if enter || (te.lost_focus() && !esc) {
                                    inline_commit = true;
                                } else if esc {
                                    inline_cancel = true;
                                }
                            } else {
                                render_dynamic_cell(
                                    ui,
                                    s,
                                    track,
                                    vis_idx,
                                    row_count,
                                    col_def,
                                    (dirty_color, error_color),
                                );
                            }
                        });
                        if pointer_pos.is_some_and(|p| col_resp.0.contains(p))
                            || col_resp.1.hovered()
                        {
                            hovered_col_i = Some(vc.col_i);
                            if let Some(ef) = edit_field_upper {
                                hovered_col_field = Some(ef);
                            }
                        }
                    }

                    let editing_hovered_cell = inline_edit.as_ref().is_some_and(|e| {
                        e.track_id == track_id
                            && hovered_col_field.is_some_and(|f| f == e.field_name)
                    });
                    let resp = row.response();
                    if !editing_hovered_cell {
                        if primary_pressed && resp.is_pointer_button_down_on() {
                            pressed_row = Some((
                                vis_idx,
                                track_id,
                                ctrl_held,
                                shift_held,
                                hovered_col_i,
                                hovered_col_field.map(str::to_string),
                            ));
                        }
                        if resp.double_clicked() {
                            double_clicked_id = Some(track_id);
                        } else if resp.clicked() {
                            released_click_row = Some((
                                vis_idx,
                                track_id,
                                ctrl_held,
                                shift_held,
                                hovered_col_i,
                                hovered_col_field.map(str::to_string),
                            ));
                        }
                    }
                    resp.context_menu(|ui| {
                        let data = RowContextMenuData {
                            is_selected,
                            ..row_ctx_data
                        };
                        render_row_context_menu(ui, s, track, &data, &mut context_action);
                    });
                })
            });

        // Header-only column resize handles & header click/drag-drop reordering
        let mut reordered_col: Option<(usize, usize)> = None;
        let mut toggle_col_idx: Option<usize> = None;
        let mut open_columns_dlg = false;
        let mut reset_columns = false;
        if !header_rects.is_empty() {
            let mut has_right_resize = vec![false; header_rects.len()];
            for (c_idx, (col_i, col_id, _, rect)) in header_rects
                .iter()
                .enumerate()
                .take(header_rects.len().saturating_sub(1))
            {
                if table_bounds.x_range().contains(rect.right()) {
                    ui.painter().vline(
                        rect.right(),
                        (rect.top() + 4.0)..=(rect.bottom() - 4.0),
                        egui::Stroke::new(1.0, tokens.border_subtle),
                    );
                }
                let col_def = &column_defs[*col_i];
                if col_def.builtin_id == Some(ColumnId::Dirty) {
                    continue;
                }
                has_right_resize[c_idx] = true;
                let handle_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.right() - 4.0, rect.top()),
                    egui::pos2(rect.right() + 4.0, rect.bottom()),
                )
                .intersect(table_bounds);
                if handle_rect.is_positive() {
                    let resize_resp = ui.interact(
                        handle_rect,
                        ui.make_persistent_id(("col_resize", col_id)),
                        egui::Sense::drag(),
                    );
                    if resize_resp.hovered() || resize_resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                        ui.painter().vline(
                            rect.right(),
                            rect.y_range(),
                            egui::Stroke::new(2.0, tokens.accent),
                        );
                    }
                    if resize_resp.dragged() {
                        let dx = resize_resp.drag_delta().x;
                        if dx.abs() > 0.0 {
                            resized_widths.push((*col_i, (col_def.width + dx).max(40.0)));
                        }
                    }
                }
            }

            for (c_idx, (col_i, col_id, _, rect)) in header_rects.iter().enumerate() {
                let left_pad = if c_idx > 0 && has_right_resize[c_idx - 1] {
                    4.0
                } else {
                    0.0
                };
                let right_pad = if has_right_resize[c_idx] { 4.0 } else { 0.0 };
                let cell_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + left_pad, rect.top()),
                    egui::pos2(rect.right() - right_pad, rect.bottom()),
                )
                .intersect(table_bounds);
                if !cell_rect.is_positive() {
                    continue;
                }
                let hdr_resp = ui.interact(
                    cell_rect,
                    ui.make_persistent_id(("col_hdr_drag", col_id)),
                    egui::Sense::click_and_drag(),
                );
                if hdr_resp.hovered() && app.dragging_col_id.is_none() {
                    ui.painter().rect_filled(
                        rect.intersect(table_bounds),
                        2.0,
                        tokens.accent.gamma_multiply(0.08),
                    );
                }
                if hdr_resp.drag_started() {
                    app.dragging_col_id = Some(col_id.clone());
                } else if hdr_resp.clicked() && app.dragging_col_id.is_none() {
                    new_sort_col_idx = Some(*col_i);
                }
                let hdr_resp = hdr_resp.on_hover_text(
                    "Click to sort (Shift+Click multi-sort) • Drag header to reorder • Right-click to toggle columns",
                );
                hdr_resp.context_menu(|ui| {
                    ui.set_min_width(180.0);
                    let visible_count = column_defs.iter().filter(|c| c.visible).count();
                    krate_scroll_vertical(ui, "col_hdr_ctx_scroll", Some(320.0), |ui| {
                        for (idx, col) in column_defs.iter().enumerate() {
                            let label = col
                                .builtin_id
                                .map(|id| s.column_label(id))
                                .unwrap_or(col.name.as_str());
                            let mut checked = col.visible;
                            let can_toggle = !checked || visible_count > 1;
                            let resp = ui.add_enabled(
                                can_toggle,
                                egui::Checkbox::new(&mut checked, label),
                            );
                            if resp.changed() {
                                toggle_col_idx = Some(idx);
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Customize Columns...").clicked() {
                        open_columns_dlg = true;
                        ui.close();
                    }
                    if ui.button("Reset Columns").clicked() {
                        reset_columns = true;
                        ui.close();
                    }
                });
            }

            if let Some(drag_id) = app.dragging_col_id.clone() {
                if let Some(from_vis_idx) =
                    header_rects.iter().position(|(_, id, _, _)| id == &drag_id)
                {
                    let pointer_pos = ui
                        .ctx()
                        .input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
                    let primary_down = ui.ctx().input(|i| i.pointer.primary_down());
                    let target_vis_idx = pointer_pos
                        .map(|pos| {
                            header_rects
                                .iter()
                                .position(|(_, _, _, r)| pos.x < r.center().x)
                                .unwrap_or(header_rects.len())
                        })
                        .unwrap_or(from_vis_idx);

                    if primary_down {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        let src_rect = header_rects[from_vis_idx].3.intersect(table_bounds);
                        ui.painter().rect_filled(
                            src_rect,
                            2.0,
                            tokens.accent.gamma_multiply(0.18),
                        );

                        if target_vis_idx != from_vis_idx && target_vis_idx != from_vis_idx + 1 {
                            let line_x = if target_vis_idx < header_rects.len() {
                                header_rects[target_vis_idx].3.left()
                            } else {
                                header_rects
                                    .last()
                                    .map(|(_, _, _, r)| r.right())
                                    .unwrap_or(table_bounds.right())
                            }
                            .clamp(table_bounds.left(), table_bounds.right());
                            ui.painter().vline(
                                line_x,
                                header_rects[from_vis_idx].3.y_range(),
                                egui::Stroke::new(2.5, tokens.accent),
                            );
                        }

                        if let Some(pos) = pointer_pos {
                            let ghost_painter = ui.ctx().layer_painter(egui::LayerId::new(
                                egui::Order::Tooltip,
                                egui::Id::unique("col_drag_ghost"),
                            ));
                            let label = &header_rects[from_vis_idx].2;
                            let galley = ghost_painter.layout_no_wrap(
                                label.clone(),
                                rack_ui::semibold_font(12.5),
                                ui.visuals().text_color(),
                            );
                            let pill_rect = egui::Rect::from_min_size(
                                pos + egui::vec2(10.0, -14.0),
                                galley.size() + egui::vec2(16.0, 8.0),
                            );
                            ghost_painter.rect(
                                pill_rect,
                                4.0,
                                ui.visuals().window_fill(),
                                egui::Stroke::new(1.0, tokens.accent),
                                egui::StrokeKind::Outside,
                            );
                            ghost_painter.galley(
                                pill_rect.min + egui::vec2(8.0, 4.0),
                                galley,
                                ui.visuals().text_color(),
                            );
                        }
                    } else {
                        app.dragging_col_id = None;
                        if target_vis_idx != from_vis_idx && target_vis_idx != from_vis_idx + 1 {
                            reordered_col = Some((from_vis_idx, target_vis_idx));
                        }
                    }
                } else {
                    app.dragging_col_id = None;
                }
            }
        }

        app.inline_edit = inline_edit;

        for (col_i, new_w) in resized_widths {
            if let Some(def) = app.settings.column_defs.get_mut(col_i) {
                def.width = new_w;
                app.ui_rev = app.ui_rev.wrapping_add(1);
            }
        }

        if let Some((from_vis, target_vis)) = reordered_col {
            let vis_indices: Vec<usize> = visible_cols.iter().map(|vc| vc.col_i).collect();
            if reorder_visible_column(&mut app.settings.column_defs, &vis_indices, from_vis, target_vis) {
                app.ui_rev = app.ui_rev.wrapping_add(1);
            }
        }

        if let Some(idx) = toggle_col_idx
            && let Some(def) = app.settings.column_defs.get_mut(idx)
        {
            def.visible = !def.visible;
            app.ui_rev = app.ui_rev.wrapping_add(1);
        }
        if open_columns_dlg {
            app.dialogs.active = ActiveDialog::Columns;
        }
        if reset_columns {
            app.settings.reset_columns();
            app.ui_rev = app.ui_rev.wrapping_add(1);
        }

        if inline_commit {
            app.commit_inline_edit();
        } else if inline_cancel {
            app.inline_edit = None;
        }

        if let Some(col_i) = new_sort_col_idx {
            let col_def = app.settings.column_defs[col_i].clone();
            app.ws.push_sort_column(&col_def, shift_held);
        }

        if let Some(id) = double_clicked_id {
            app.armed_inline_edit_cell = None;
            app.last_clicked_cell = None;
            app.row_pressed_on_down = false;
            app.ws.selected_ids.clear();
            app.ws.selected_ids.insert(id);
            app.invalidate_selection_caches();
            app.ensure_selected_covers_loaded();
            ui.ctx().request_repaint();
            app.preview_selected_internally();
        } else {
            if let Some((vis_idx, track_id, ctrl, shift, col_i_opt, col_field)) = pressed_row {
                app.row_pressed_on_down = !primary_released;
                let sole_selected =
                    app.ws.selected_ids.len() == 1 && app.ws.selected_ids.contains(&track_id);
                let same_cell = col_i_opt
                    .is_some_and(|ci| app.last_clicked_cell == Some((track_id, ci)));
                if sole_selected
                    && same_cell
                    && !ctrl
                    && !shift
                    && let Some(ci) = col_i_opt
                    && let Some(ref fk) = col_field
                    && is_inline_editable_cell_field(fk)
                {
                    app.armed_inline_edit_cell = Some((track_id, ci, fk.clone()));
                } else {
                    app.armed_inline_edit_cell = None;
                    if !sole_selected || ctrl || shift {
                        app.last_clicked_cell = None;
                    }
                }
                if let Some(fk) = col_field {
                    app.last_clicked_edit_field = fk;
                }
                if !sole_selected || ctrl || shift {
                    handle_row_selection(app, ui.ctx(), vis_idx, track_id, ctrl, shift);
                }
            } else if primary_released {
                app.row_pressed_on_down = false;
            }

            if let Some((vis_idx, track_id, ctrl, shift, col_i_opt, col_field)) = released_click_row
            {
                if let Some((armed_id, armed_col, armed_field)) = app.armed_inline_edit_cell.take()
                    && armed_id == track_id
                    && Some(armed_col) == col_i_opt
                    && !ctrl
                    && !shift
                {
                    app.last_clicked_cell = None;
                    app.start_inline_edit(track_id, &armed_field);
                } else {
                    if !was_pressed_on_down {
                        handle_row_selection(app, ui.ctx(), vis_idx, track_id, ctrl, shift);
                    }
                    if let Some(fk) = col_field {
                        app.last_clicked_edit_field = fk;
                    }
                    app.last_clicked_cell = if !ctrl && !shift {
                        col_i_opt.map(|ci| (track_id, ci))
                    } else {
                        None
                    };
                }
            } else if primary_released {
                app.armed_inline_edit_cell = None;
            }
        }

        if let Some(act) = context_action {
            handle_row_context_action(app, s, act);
        }
    });
}

fn handle_row_selection(
    app: &mut KrateApp,
    ctx: &egui::Context,
    vis_idx: usize,
    track_id: u64,
    ctrl: bool,
    shift: bool,
) {
    let prev_sel = (app.settings.auto_save_on_selection_change && !app.worker_status.saving)
        .then(|| app.ws.selected_ids.clone());
    app.ws
        .select_row_with_modifiers(vis_idx, track_id, ctrl, shift);
    if let Some(prev) = prev_sel {
        app.on_selection_changed(&prev);
    }
    app.invalidate_selection_caches();
    app.ensure_selected_covers_loaded();
    ctx.request_repaint();
}

fn is_inline_editable_cell_field(field_upper: &str) -> bool {
    !field_upper.is_empty() && (!field_upper.starts_with('_') || field_upper == "_FILENAME")
}

fn reorder_visible_column(
    defs: &mut Vec<crate::core::settings::ColumnDef>,
    visible_col_indices: &[usize],
    from_vis: usize,
    target_vis: usize,
) -> bool {
    if from_vis >= visible_col_indices.len()
        || target_vis > visible_col_indices.len()
        || target_vis == from_vis
        || target_vis == from_vis + 1
    {
        return false;
    }
    let from_col_i = visible_col_indices[from_vis];
    let target_col_i = if target_vis < visible_col_indices.len() {
        visible_col_indices[target_vis]
    } else {
        visible_col_indices
            .last()
            .copied()
            .map(|i| i + 1)
            .unwrap_or(defs.len())
    };
    let item = defs.remove(from_col_i);
    let insert_idx = if from_col_i < target_col_i {
        target_col_i.saturating_sub(1)
    } else {
        target_col_i
    };
    defs.insert(insert_idx.min(defs.len()), item);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings::ColumnDef;

    fn make_cols(specs: &[(&str, bool)]) -> Vec<ColumnDef> {
        specs
            .iter()
            .map(|(id, vis)| ColumnDef {
                id: (*id).to_string(),
                name: (*id).to_string(),
                value_pattern: String::new(),
                edit_field: None,
                sort_pattern: None,
                numeric_sort: false,
                visible: *vis,
                width: 100.0,
                builtin_id: None,
            })
            .collect()
    }

    fn vis_indices(cols: &[ColumnDef]) -> Vec<usize> {
        cols.iter()
            .enumerate()
            .filter_map(|(i, c)| c.visible.then_some(i))
            .collect()
    }

    fn vis_ids(cols: &[ColumnDef]) -> Vec<&str> {
        cols.iter()
            .filter(|c| c.visible)
            .map(|c| c.id.as_str())
            .collect()
    }

    #[test]
    fn reorder_visible_column_handles_hidden_cols_and_edges() {
        let mut cols = make_cols(&[("A", true), ("B", false), ("C", true), ("D", true)]);
        let vis = vis_indices(&cols);
        assert!(!reorder_visible_column(&mut cols, &vis, 1, 1));
        assert!(!reorder_visible_column(&mut cols, &vis, 1, 2));

        // Move D (vis 2) before C (vis 1)
        assert!(reorder_visible_column(&mut cols, &vis, 2, 1));
        assert_eq!(vis_ids(&cols), vec!["A", "D", "C"]);

        // Move A (vis 0) to end (target_vis = 3)
        let vis2 = vis_indices(&cols);
        assert!(reorder_visible_column(&mut cols, &vis2, 0, 3));
        assert_eq!(vis_ids(&cols), vec!["D", "C", "A"]);
        assert!(cols.iter().any(|c| c.id == "B" && !c.visible));
    }

    #[test]
    fn inline_editable_cell_field_allows_tags_and_filename_but_blocks_path_and_technical() {
        assert!(is_inline_editable_cell_field("TITLE"));
        assert!(is_inline_editable_cell_field("ARTIST"));
        assert!(is_inline_editable_cell_field("_FILENAME"));
        assert!(!is_inline_editable_cell_field("_PATH"));
        assert!(!is_inline_editable_cell_field("_DIRECTORY"));
        assert!(!is_inline_editable_cell_field("_FOLDERPATH"));
        assert!(!is_inline_editable_cell_field("_LENGTH"));
        assert!(!is_inline_editable_cell_field("_BITRATE"));
        assert!(!is_inline_editable_cell_field("_CODEC"));
        assert!(!is_inline_editable_cell_field(""));
    }
}

