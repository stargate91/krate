mod cells;
mod context_menu;
mod filter_bar;

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::settings::ColumnId;
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, icon_button};
use crate::ui::scrollbar::KrateTableScrollCtx;

use cells::render_dynamic_cell;
use context_menu::{RowContextAction, handle_row_context_action, render_row_context_menu};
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
            return;
        }

        let row_count = app.ws.visible_indices.len();
        let mut pressed_row: Option<(usize, u64, bool, bool, Option<String>)> = None;
        let mut clicked_row: Option<(usize, u64, bool, bool, Option<String>)> = None;
        let mut double_clicked_id: Option<u64> = None;
        let mut context_action: Option<RowContextAction> = None;
        let mut new_sort_col_idx: Option<usize> = None;

        let wants_kb = ui.ctx().egui_wants_keyboard_input();
        let (ctrl_held, shift_held, primary_pressed, primary_released, arrow_move) =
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
                    arrow,
                )
            });

        if let Some((delta, shift_arrow)) = arrow_move {
            let prev_sel = (app.settings.auto_save_on_selection_change && !app.worker_status.saving)
                .then(|| app.ws.selected_ids.clone());
            if app.ws.step_selection_by(delta, shift_arrow).is_some() {
                if let Some(prev) = prev_sel {
                    app.on_selection_changed(&prev);
                }
                app.invalidate_selection_caches();
                app.ensure_selected_covers_loaded();
                ui.ctx().request_repaint();
            }
        }

        let dirty_color = egui::Color32::from_rgb(235, 165, 50);
        let error_color = egui::Color32::from_rgb(225, 80, 80);

        let mut inline_edit = app.inline_edit.take();
        let mut resized_widths: Vec<(usize, f32)> = Vec::new();
        let column_defs = &app.settings.column_defs;
        let external_tools = &app.settings.external_tools;
        let was_pressed_on_down = app.row_pressed_on_down;
        let col_count = visible_cols.len();
        let scroll_to_row = app.ws.scroll_to_vis_idx.take();
        let table_scroll_ctx = KrateTableScrollCtx::prepare(ui, "tracks_table_krate_scroll");

        let scroll_out = ui
            .scope_builder(
                egui::UiBuilder::new().max_rect(table_scroll_ctx.max_table_rect),
                |ui| {
                    let mut table = TableBuilder::new(ui)
                        .id_salt("tracks_table")
                        .striped(app.settings.show_grid_lines)
                        .resizable(true)
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        )
                        .sense(egui::Sense::click())
                        .cell_layout(egui::Layout::left_to_right(egui::Align::Center));

                    if let Some(scroll_row) = scroll_to_row {
                        table = table.scroll_to_row(scroll_row, None);
                    } else if let Some(offset_y) = table_scroll_ctx.pending_offset_y {
                        table = table.vertical_scroll_offset(offset_y);
                    }

                    for (idx, vc) in visible_cols.iter().enumerate() {
                        let col_def = &column_defs[vc.col_i];
                        let is_last = idx + 1 == col_count;
                        let col = if col_def.builtin_id == Some(ColumnId::Dirty) {
                            Column::exact(col_def.width).clip(true)
                        } else if is_last {
                            Column::remainder().at_least(60.0).clip(true)
                        } else {
                            Column::initial(col_def.width).at_least(40.0).clip(true)
                        };
                        table = table.column(col);
                    }

                    table
                        .header(24.0, |mut header| {
                for (c_idx, vc) in visible_cols.iter().enumerate() {
                    let col_i = vc.col_i;
                    let col_def = &column_defs[col_i];
                    let (col_rect, _) = header.col(|ui| {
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
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new(label).strong())
                                    .frame(false),
                            )
                            .on_hover_text("Click to sort, Shift+Click to add secondary sort level")
                            .clicked()
                        {
                            new_sort_col_idx = Some(col_i);
                        }
                    });
                    if c_idx + 1 < col_count
                        && col_def.builtin_id != Some(ColumnId::Dirty)
                        && (col_rect.width() - col_def.width).abs() > 1.5
                    {
                        resized_widths.push((col_i, col_rect.width().max(40.0)));
                    }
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
                        if col_resp.1.hovered()
                            && let Some(ef) = edit_field_upper
                        {
                            hovered_col_field = Some(ef);
                        }
                    }

                    let resp = row.response();
                    if primary_pressed && resp.is_pointer_button_down_on() {
                        pressed_row = Some((
                            vis_idx,
                            track_id,
                            ctrl_held,
                            shift_held,
                            hovered_col_field.map(str::to_string),
                        ));
                    } else if !was_pressed_on_down && resp.clicked() {
                        clicked_row = Some((
                            vis_idx,
                            track_id,
                            ctrl_held,
                            shift_held,
                            hovered_col_field.map(str::to_string),
                        ));
                    }
                    if resp.double_clicked() {
                        double_clicked_id = Some(track_id);
                    }
                    resp.context_menu(|ui| {
                        render_row_context_menu(
                            ui,
                            s,
                            track,
                            column_defs,
                            external_tools,
                            &mut context_action,
                        );
                    });
                })
            })
                },
            )
            .inner;

        table_scroll_ctx.finish(ui, &scroll_out);

        app.inline_edit = inline_edit;

        for (col_i, new_w) in resized_widths {
            if let Some(def) = app.settings.column_defs.get_mut(col_i) {
                def.width = new_w;
            }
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

        if let Some((vis_idx, track_id, ctrl, shift, col_field)) = pressed_row {
            app.row_pressed_on_down = !primary_released;
            if let Some(fk) = col_field {
                app.last_clicked_edit_field = fk;
            }
            handle_row_selection(app, ui.ctx(), vis_idx, track_id, ctrl, shift);
        } else {
            if primary_released {
                app.row_pressed_on_down = false;
            }
            if let Some((vis_idx, track_id, ctrl, shift, col_field)) = clicked_row {
                if let Some(fk) = col_field {
                    app.last_clicked_edit_field = fk;
                }
                handle_row_selection(app, ui.ctx(), vis_idx, track_id, ctrl, shift);
            }
        }

        if let Some(id) = double_clicked_id {
            app.ws.selected_ids.clear();
            app.ws.selected_ids.insert(id);
            app.invalidate_selection_caches();
            app.ensure_selected_covers_loaded();
            ui.ctx().request_repaint();
            app.preview_selected_internally();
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

