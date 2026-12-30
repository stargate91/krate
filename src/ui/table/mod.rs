mod cells;
mod context_menu;
mod filter_bar;
pub(crate) mod filter_menu;
mod header;
mod interaction;

pub(crate) use context_menu::RowContextAction;
pub use interaction::{InlineCellEdit, TableInteractionState};

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::settings::ColumnId;
use crate::ui::icons::{IconKind, icon_button};
use crate::ui::{ActiveDialog, KrateApp};

use cells::render_dynamic_cell;
use context_menu::{RowContextMenuData, render_row_context_menu};
pub use filter_bar::show_filter_bar;
use header::{HeaderRect, VisibleCol, handle_header_interactions, render_table_header};
use interaction::{RowClickEvent, apply_row_pointer_events, read_table_input};

pub fn show_table_panel(app: &mut KrateApp, ui: &mut egui::Ui) {
    let s = app.strings();
    let mut inline_commit = false;
    let mut inline_cancel = false;

    egui::CentralPanel::default().show(ui, |ui| {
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

        let visible_cols: Vec<VisibleCol> = app
            .settings
            .ui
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
        let mut pressed_row: Option<RowClickEvent> = None;
        let mut released_click_row: Option<RowClickEvent> = None;
        let mut double_clicked_id: Option<u64> = None;
        let mut context_action: Option<RowContextAction> = None;

        let input = read_table_input(ui.ctx(), app.table.inline_edit.is_some());
        if let Some((delta, shift_arrow)) = input.arrow_move {
            let prev_sel = (app.settings.io.auto_save_on_selection_change && !app.worker_status.saving)
                .then(|| app.ws.selected_ids.clone());
            if app.ws.step_selection_by(delta, shift_arrow).is_some() {
                app.table.clear_cell_arm();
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

        let mut inline_edit = app.table.inline_edit.take();
        let cols_sig = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for vc in &visible_cols {
                let cd = &app.settings.ui.column_defs[vc.col_i];
                vc.col_i.hash(&mut h);
                cd.value_pattern.hash(&mut h);
                cd.edit_field.hash(&mut h);
            }
            h.finish()
        };
        app.table.cell_cache.ensure_rev((
            app.ws.drafts_rev,
            app.covers.covers_rev,
            row_count,
            cols_sig,
        ));
        let cell_cache = &mut app.table.cell_cache;
        let loaded_covers = &app.covers.cache.loaded;
        let column_defs = &app.settings.ui.column_defs;
        let external_tools = &app.settings.presets.external_tools;
        let action_groups = &app.settings.presets.action_groups;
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
        let was_pressed_on_down = app.table.row_pressed_on_down;
        let col_count = visible_cols.len();
        let scroll_to_row = app.ws.scroll_to_vis_idx.take();
        let table_bounds = ui.available_rect_before_wrap();
        let mut header_rects: Vec<HeaderRect> = Vec::with_capacity(col_count);

        let mut table = TableBuilder::new(ui)
            .id_salt("tracks_table")
            .striped(app.settings.ui.show_grid_lines)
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
                header_rects = render_table_header(
                    &mut header,
                    &visible_cols,
                    column_defs,
                    &app.ws.sort_stack,
                    app.ws.manual_order_mode,
                    s,
                );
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
                                    vc.col_i,
                                    col_def,
                                    (dirty_color, error_color),
                                    cell_cache,
                                    loaded_covers,
                                );
                            }
                        });
                        if input.pointer_pos.is_some_and(|p| col_resp.0.contains(p))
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
                        if input.primary_pressed && resp.is_pointer_button_down_on() {
                            pressed_row = Some(RowClickEvent {
                                vis_idx,
                                track_id,
                                ctrl: input.ctrl_held,
                                shift: input.shift_held,
                                col_i: hovered_col_i,
                                col_field: hovered_col_field.map(str::to_string),
                            });
                        }
                        if resp.double_clicked() {
                            double_clicked_id = Some(track_id);
                        } else if resp.clicked() {
                            released_click_row = Some(RowClickEvent {
                                vis_idx,
                                track_id,
                                ctrl: input.ctrl_held,
                                shift: input.shift_held,
                                col_i: hovered_col_i,
                                col_field: hovered_col_field.map(str::to_string),
                            });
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

        let header_out = handle_header_interactions(
            ui,
            s,
            table_bounds,
            &header_rects,
            &visible_cols,
            &mut app.settings.ui.column_defs,
            &mut app.table.dragging_col_id,
        );

        app.table.inline_edit = inline_edit;

        if header_out.ui_changed {
            app.ui_rev = app.ui_rev.wrapping_add(1);
        }
        if header_out.open_columns_dlg {
            app.dialogs.active = ActiveDialog::Columns;
        }
        if header_out.reset_columns {
            app.settings.reset_columns();
            app.ui_rev = app.ui_rev.wrapping_add(1);
        }

        if inline_commit {
            app.commit_inline_edit();
        } else if inline_cancel {
            app.table.inline_edit = None;
        }

        if let Some(col_i) = header_out.sort_col_idx {
            let col_def = app.settings.ui.column_defs[col_i].clone();
            app.ws.push_sort_column(&col_def, input.shift_held);
        }

        apply_row_pointer_events(
            app,
            ui.ctx(),
            was_pressed_on_down,
            input.primary_released,
            double_clicked_id,
            pressed_row,
            released_click_row,
        );

        if let Some(act) = context_action {
            app.handle_row_context_action(act);
        }
    });
}
