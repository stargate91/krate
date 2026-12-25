mod cells;
mod context_menu;
mod filter_bar;

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::settings::{ColumnDef, ColumnId};
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, icon_button};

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
                    ui.add_space(60.0);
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

        let visible_cols: Vec<ColumnDef> = app
            .settings
            .column_defs
            .iter()
            .filter(|c| c.visible)
            .cloned()
            .collect();

        if visible_cols.is_empty() {
            ui.label(s.table_all_cols_hidden);
            return;
        }

        let row_count = app.ws.visible_indices.len();
        let mut clicked_row: Option<(usize, u64, bool, bool, Option<String>)> = None;
        let mut double_clicked_id: Option<u64> = None;
        let mut context_action: Option<RowContextAction> = None;
        let mut new_sort_col: Option<ColumnDef> = None;

        let wants_kb = ui.ctx().egui_wants_keyboard_input();
        let (ctrl_held, shift_held, arrow_move) = ui.ctx().input(|i| {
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
            (i.modifiers.command, i.modifiers.shift, arrow)
        });

        if let Some((delta, shift_arrow)) = arrow_move {
            let prev_sel = app.ws.selected_ids.clone();
            if app.ws.step_selection_by(delta, shift_arrow).is_some() {
                app.on_selection_changed(&prev_sel);
                app.cover_texture = None;
                app.editor_sync_needed = true;
            }
        }

        let mut table = TableBuilder::new(ui)
            .id_salt("tracks_table")
            .striped(app.settings.show_grid_lines)
            .resizable(true)
            .sense(egui::Sense::click())
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center));

        if let Some(scroll_row) = app.ws.scroll_to_vis_idx.take() {
            table = table.scroll_to_row(scroll_row, None);
        }

        for (idx, col_def) in visible_cols.iter().enumerate() {
            let is_last = idx + 1 == visible_cols.len();
            let col = if col_def.builtin_id == Some(ColumnId::Dirty) {
                Column::exact(col_def.width).clip(true)
            } else if is_last {
                Column::remainder().at_least(60.0).clip(true)
            } else {
                Column::initial(col_def.width).at_least(40.0).clip(true)
            };
            table = table.column(col);
        }

        let dirty_color = egui::Color32::from_rgb(235, 165, 50);
        let error_color = egui::Color32::from_rgb(225, 80, 80);

        let mut inline_edit = app.inline_edit.take();
        let mut resized_widths: Vec<(String, f32)> = Vec::new();
        let col_count = visible_cols.len();
        let external_tools = &app.settings.external_tools;

        table
            .header(24.0, |mut header| {
                for (c_idx, col_def) in visible_cols.iter().enumerate() {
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
                            .map(|id| s.column_label(id).to_string())
                            .unwrap_or_else(|| col_def.name.clone());
                        let label = format!("{col_title}{arrow}");
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new(label).strong())
                                    .frame(false),
                            )
                            .on_hover_text("Click to sort, Shift+Click to add secondary sort level")
                            .clicked()
                        {
                            new_sort_col = Some(col_def.clone());
                        }
                    });
                    if c_idx + 1 < col_count
                        && col_def.builtin_id != Some(ColumnId::Dirty)
                        && (col_rect.width() - col_def.width).abs() > 1.5
                    {
                        resized_widths.push((col_def.id.clone(), col_rect.width().max(40.0)));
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

                    let mut clicked_col_field: Option<String> = None;

                    for col_def in &visible_cols {
                        let edit_field_upper = col_def
                            .edit_field
                            .as_deref()
                            .map(|f| f.trim().to_ascii_uppercase())
                            .filter(|f| !f.is_empty());
                        let col_resp = row.col(|ui| {
                            if let Some(edit) = inline_edit.as_mut()
                                && edit.track_id == track_id
                                && edit_field_upper.as_deref() == Some(edit.field_name.as_str())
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
                            clicked_col_field = Some(ef);
                        }
                    }

                    let resp = row.response();
                    if resp.clicked() {
                        clicked_row = Some((
                            vis_idx,
                            track_id,
                            ctrl_held,
                            shift_held,
                            clicked_col_field,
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
                            &visible_cols,
                            external_tools,
                            &mut context_action,
                        );
                    });
                });
            });

        app.inline_edit = inline_edit;

        for (cid, new_w) in resized_widths {
            if let Some(def) = app.settings.column_defs.iter_mut().find(|c| c.id == cid) {
                def.width = new_w;
            }
        }

        if inline_commit {
            app.commit_inline_edit();
        } else if inline_cancel {
            app.inline_edit = None;
        }

        if let Some(col_def) = new_sort_col {
            app.ws.push_sort_column(&col_def, shift_held);
        }

        if let Some((vis_idx, track_id, ctrl, shift, col_field)) = clicked_row {
            if let Some(fk) = col_field {
                app.last_clicked_edit_field = fk;
            }
            handle_row_selection(app, vis_idx, track_id, ctrl, shift);
        }

        if let Some(id) = double_clicked_id {
            app.ws.selected_ids.clear();
            app.ws.selected_ids.insert(id);
            app.editor_sync_needed = true;
            app.preview_selected_internally();
        }

        if let Some(act) = context_action {
            handle_row_context_action(app, s, act);
        }
    });
}

fn handle_row_selection(
    app: &mut KrateApp,
    vis_idx: usize,
    track_id: u64,
    ctrl: bool,
    shift: bool,
) {
    let prev_sel = app.ws.selected_ids.clone();
    app.ws
        .select_row_with_modifiers(vis_idx, track_id, ctrl, shift);
    app.on_selection_changed(&prev_sel);
    app.cover_texture = None;
    app.editor_sync_needed = true;
}

