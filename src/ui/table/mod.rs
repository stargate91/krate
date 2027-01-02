mod cells;
mod context_menu;
mod filter_bar;
pub(crate) mod filter_menu;
mod header;
mod interaction;

pub(crate) use context_menu::RowContextAction;
pub use interaction::{InlineCellEdit, TableInteractionState};

use eframe::egui;

use crate::ui::icons::{IconKind, icon_button};
use crate::ui::{ActiveDialog, KrateApp};

use cells::render_dynamic_cell;
use context_menu::{RowContextMenuData, render_row_context_menu};
pub use filter_bar::show_filter_bar;
use header::{VisibleCol, handle_header_interactions, render_table_header};
use interaction::{RowClickEvent, apply_row_pointer_events, read_table_input};

const HEADER_HEIGHT: f32 = 24.0;
const ROW_HEIGHT: f32 = 24.0;
const CELL_PAD_X: f32 = 6.0;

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
            app.request_selection_action(crate::ui::PendingSelectionAction::StepArrow {
                delta,
                shift: shift_arrow,
            });
            ui.ctx().request_repaint();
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
            app.ws.content_rev,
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

        let mut col_widths: Vec<f32> = Vec::with_capacity(col_count);
        let mut fixed_sum = 0.0f32;
        for (idx, vc) in visible_cols.iter().enumerate() {
            let col_def = &column_defs[vc.col_i];
            if idx + 1 == col_count {
                let last_min = col_def.width.max(60.0);
                col_widths.push(last_min.max(table_bounds.width() - fixed_sum));
            } else {
                let w = col_def.width.max(40.0);
                fixed_sum += w;
                col_widths.push(w);
            }
        }
        let total_w: f32 = col_widths.iter().sum();

        let scroll_x_id = ui.make_persistent_id("tracks_table_scroll_x");
        let prev_scroll_x: f32 = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(scroll_x_id))
            .unwrap_or(0.0);
        let max_scroll_x = (total_w - table_bounds.width()).max(0.0);
        let clamped_scroll_x = prev_scroll_x.clamp(0.0, max_scroll_x);

        // Allocate pinned header strip synchronized horizontally with the body ScrollArea.
        let (header_viewport, _) = ui.allocate_exact_size(
            egui::vec2(table_bounds.width(), HEADER_HEIGHT),
            egui::Sense::hover(),
        );
        let header_rects = render_table_header(
            ui,
            header_viewport,
            clamped_scroll_x,
            &visible_cols,
            &col_widths,
            column_defs,
            &app.ws.sort_stack,
            app.ws.manual_order_mode,
            s,
        );

        let body_viewport_h = ui.available_height().max(0.0);
        let mut scroll_area = egui::ScrollArea::both()
            .id_salt("tracks_table_scroll_both")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded);

        if let Some(target_row) = scroll_to_row {
            let target_top = target_row as f32 * ROW_HEIGHT;
            let target_bottom = target_top + ROW_HEIGHT;
            let area_id = ui.scope_id().with("tracks_table_scroll_both");
            let cur_y = egui::scroll_area::State::load(ui.ctx(), area_id)
                .map(|st| st.clamped_offset().y)
                .unwrap_or(0.0);
            if target_top < cur_y {
                scroll_area = scroll_area.vertical_scroll_offset(target_top);
            } else if target_bottom > cur_y + body_viewport_h {
                scroll_area = scroll_area
                    .vertical_scroll_offset((target_bottom - body_viewport_h).max(0.0));
            }
        }

        let striped = app.settings.ui.show_grid_lines;
        let show_selection_bg = ui.visuals().selection.bg_fill;
        let stripe_bg = ui.visuals().faint_bg_color;
        let hover_bg = ui.visuals().widgets.hovered.bg_fill.gamma_multiply(0.35);

        let scroll_out = scroll_area.show_rows(ui, ROW_HEIGHT, row_count, |ui, row_range| {
            ui.set_min_width(total_w);
            ui.spacing_mut().item_spacing.y = 0.0;

            for vis_idx in row_range {
                let track_idx = app.ws.visible_indices[vis_idx];
                let track = &app.ws.tracks[track_idx];
                let track_id = track.id;
                let is_selected = app.ws.selected_ids.contains(&track_id);

                let (row_rect, row_resp) = ui.allocate_exact_size(
                    egui::vec2(total_w, ROW_HEIGHT),
                    egui::Sense::click(),
                );

                if is_selected {
                    ui.painter().rect_filled(row_rect, 0.0, show_selection_bg);
                } else if row_resp.hovered() {
                    ui.painter().rect_filled(row_rect, 0.0, hover_bg);
                } else if striped && vis_idx % 2 == 1 {
                    ui.painter().rect_filled(row_rect, 0.0, stripe_bg);
                }

                let mut hovered_col_i: Option<usize> = None;
                let mut hovered_col_field: Option<&str> = None;
                let mut cur_x = 0.0f32;

                for (c_idx, vc) in visible_cols.iter().enumerate() {
                    let w = col_widths[c_idx];
                    let col_def = &column_defs[vc.col_i];
                    let edit_field_upper = vc.edit_field_upper.as_deref();
                    let cell_outer = egui::Rect::from_min_max(
                        egui::pos2(row_rect.left() + cur_x, row_rect.top()),
                        egui::pos2(row_rect.left() + cur_x + w, row_rect.bottom()),
                    );
                    cur_x += w;

                    if input.pointer_pos.is_some_and(|p| cell_outer.contains(p)) {
                        hovered_col_i = Some(vc.col_i);
                        if let Some(ef) = edit_field_upper {
                            hovered_col_field = Some(ef);
                        }
                    }

                    let cell_inner = egui::Rect::from_min_max(
                        egui::pos2(cell_outer.left() + CELL_PAD_X, cell_outer.top()),
                        egui::pos2(cell_outer.right() - CELL_PAD_X, cell_outer.bottom()),
                    );
                    if cell_inner.is_positive() {
                        let mut cell_ui = ui.new_child(
                            egui::UiBuilder::new()
                                .id_salt(("tcell", vis_idx, vc.col_i))
                                .max_rect(cell_inner)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        );
                        cell_ui.shrink_clip_rect(cell_outer);
                        cell_ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);

                        if let Some(edit) = inline_edit.as_mut()
                            && edit.track_id == track_id
                            && edit_field_upper == Some(edit.field_name.as_str())
                        {
                            let te = cell_ui.add(
                                egui::TextEdit::singleline(&mut edit.buffer)
                                    .desired_width(f32::INFINITY),
                            );
                            if edit.just_started {
                                te.request_focus();
                                edit.just_started = false;
                            }
                            let enter = te.lost_focus()
                                && cell_ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
                            let esc = cell_ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
                            if enter || (te.lost_focus() && !esc) {
                                inline_commit = true;
                            } else if esc {
                                inline_cancel = true;
                            }
                        } else {
                            render_dynamic_cell(
                                &mut cell_ui,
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
                    }
                }

                let editing_hovered_cell = inline_edit.as_ref().is_some_and(|e| {
                    e.track_id == track_id
                        && hovered_col_field.is_some_and(|f| f == e.field_name)
                });
                if !editing_hovered_cell {
                    if input.primary_pressed && row_resp.is_pointer_button_down_on() {
                        pressed_row = Some(RowClickEvent {
                            vis_idx,
                            track_id,
                            ctrl: input.ctrl_held,
                            shift: input.shift_held,
                            col_i: hovered_col_i,
                            col_field: hovered_col_field.map(str::to_string),
                        });
                    }
                    if row_resp.double_clicked() {
                        double_clicked_id = Some(track_id);
                    } else if row_resp.clicked() {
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
                row_resp.context_menu(|ui| {
                    let data = RowContextMenuData {
                        is_selected,
                        ..row_ctx_data
                    };
                    render_row_context_menu(ui, s, track, &data, &mut context_action);
                });
            }
        });

        let new_scroll_x = scroll_out.state.clamped_offset().x.clamp(0.0, max_scroll_x);
        ui.ctx().data_mut(|d| {
            d.insert_temp(scroll_x_id, new_scroll_x);
        });
        if (new_scroll_x - clamped_scroll_x).abs() > 0.25 {
            ui.ctx().request_repaint();
        }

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

        if pressed_row.is_some() || released_click_row.is_some() {
            app.active_focus_zone = crate::ui::FocusZone::Table;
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
