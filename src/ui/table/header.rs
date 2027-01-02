use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::settings::ColumnDef;
use crate::core::sort::SortColumnSpec;
use crate::ui::scrollbar::krate_scroll_vertical;

pub(super) struct VisibleCol {
    pub col_i: usize,
    pub edit_field_upper: Option<String>,
}

pub(super) struct HeaderRect {
    pub col_i: usize,
    pub col_id: String,
    pub label: String,
    pub rect: egui::Rect,
}

#[derive(Default)]
pub(super) struct HeaderOutcome {
    pub ui_changed: bool,
    pub sort_col_idx: Option<usize>,
    pub open_columns_dlg: bool,
    pub reset_columns: bool,
}

pub(super) fn render_table_header(
    ui: &mut egui::Ui,
    header_viewport: egui::Rect,
    scroll_x: f32,
    visible_cols: &[VisibleCol],
    col_widths: &[f32],
    column_defs: &[ColumnDef],
    sort_stack: &[SortColumnSpec],
    manual_order_mode: bool,
    s: &Strings,
) -> Vec<HeaderRect> {
    let tokens = rack_ui::theme_tokens(ui.ctx());
    ui.painter()
        .rect_filled(header_viewport, 0.0, ui.visuals().panel_fill);
    ui.painter().hline(
        header_viewport.x_range(),
        header_viewport.bottom() - 0.5,
        egui::Stroke::new(1.0, tokens.border_subtle),
    );

    let painter = ui.painter().with_clip_rect(header_viewport);
    let mut header_rects = Vec::with_capacity(visible_cols.len());
    let mut cur_x = 0.0f32;

    for (vis_idx, vc) in visible_cols.iter().enumerate() {
        let col_i = vc.col_i;
        let col_def = &column_defs[col_i];
        let w = col_widths[vis_idx];
        let x0 = header_viewport.left() + cur_x - scroll_x;
        let col_rect = egui::Rect::from_min_max(
            egui::pos2(x0, header_viewport.top()),
            egui::pos2(x0 + w, header_viewport.bottom()),
        );
        cur_x += w;

        let arrow = if !manual_order_mode {
            if let Some((pos, spec)) = sort_stack
                .iter()
                .enumerate()
                .find(|(_, sp)| sp.column_id == col_def.id)
            {
                let dir = if spec.ascending { "v" } else { "^" };
                if sort_stack.len() > 1 {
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

        let vis_col_rect = col_rect.intersect(header_viewport);
        if vis_col_rect.is_positive() {
            let text_clip = egui::Rect::from_min_max(
                egui::pos2(col_rect.left() + 6.0, col_rect.top()),
                egui::pos2(col_rect.right() - 6.0, col_rect.bottom()),
            )
            .intersect(header_viewport);
            if text_clip.is_positive() {
                painter.with_clip_rect(text_clip).text(
                    egui::pos2(col_rect.left() + 6.0, col_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &label,
                    rack_ui::semibold_font(12.5),
                    ui.visuals().text_color(),
                );
            }
        }

        header_rects.push(HeaderRect {
            col_i,
            col_id: col_def.id.clone(),
            label,
            rect: col_rect,
        });
    }

    header_rects
}

#[derive(Clone, Debug)]
struct ResizeAnchor {
    col_id: String,
    start_x: f32,
    start_width: f32,
}

const RESIZE_HALF_HIT: f32 = 5.0;
const MIN_COL_WIDTH: f32 = 40.0;

pub(super) fn handle_header_interactions(
    ui: &mut egui::Ui,
    s: &Strings,
    table_bounds: egui::Rect,
    header_rects: &[HeaderRect],
    visible_cols: &[VisibleCol],
    column_defs: &mut Vec<ColumnDef>,
    dragging_col_id: &mut Option<String>,
) -> HeaderOutcome {
    let mut outcome = HeaderOutcome::default();
    if header_rects.is_empty() {
        return outcome;
    }

    let tokens = rack_ui::theme_tokens(ui.ctx());
    let mut resized_widths: Vec<(usize, f32)> = Vec::new();
    let mut reordered_col: Option<(usize, usize)> = None;
    let mut toggle_col_idx: Option<usize> = None;
    let anchor_id = ui.make_persistent_id("col_resize_anchor");
    let mut resize_anchor: Option<ResizeAnchor> = ui
        .ctx()
        .data(|d| d.get_temp::<ResizeAnchor>(anchor_id));
    let pointer_x = ui
        .ctx()
        .input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()))
        .map(|p| p.x);
    let mut any_resize_active = false;

    let mut has_right_resize = vec![false; header_rects.len()];
    for (c_idx, hr) in header_rects
        .iter()
        .enumerate()
        .take(header_rects.len().saturating_sub(1))
    {
        let next_left = header_rects[c_idx + 1].rect.left();
        let divider_x = (hr.rect.right() + next_left) * 0.5;
        if table_bounds.x_range().contains(divider_x) {
            ui.painter().vline(
                divider_x,
                hr.rect.y_range(),
                egui::Stroke::new(1.0, tokens.border_subtle),
            );
        }
        let col_def = &column_defs[hr.col_i];
        has_right_resize[c_idx] = true;
        let handle_rect = egui::Rect::from_min_max(
            egui::pos2(divider_x - RESIZE_HALF_HIT, hr.rect.top()),
            egui::pos2(divider_x + RESIZE_HALF_HIT, hr.rect.bottom()),
        )
        .intersect(table_bounds);
        if handle_rect.is_positive() {
            let resize_resp = ui.interact(
                handle_rect,
                ui.make_persistent_id(("col_resize", &hr.col_id)),
                egui::Sense::drag(),
            );
            if resize_resp.drag_started()
                && let Some(px) = pointer_x
            {
                resize_anchor = Some(ResizeAnchor {
                    col_id: hr.col_id.clone(),
                    start_x: px,
                    start_width: col_def.width.max(MIN_COL_WIDTH),
                });
            }
            let is_this_resizing = resize_resp.dragged()
                && resize_anchor
                    .as_ref()
                    .is_some_and(|a| a.col_id == hr.col_id);
            if resize_resp.hovered() || is_this_resizing {
                any_resize_active = true;
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                let guide_bottom = if is_this_resizing {
                    table_bounds.bottom()
                } else {
                    hr.rect.bottom()
                };
                ui.painter().vline(
                    divider_x,
                    hr.rect.top()..=guide_bottom,
                    egui::Stroke::new(2.0, tokens.accent),
                );
            }
            if is_this_resizing {
                if let (Some(anchor), Some(px)) = (resize_anchor.as_ref(), pointer_x) {
                    let new_w = (anchor.start_width + (px - anchor.start_x)).max(MIN_COL_WIDTH);
                    if (new_w - col_def.width).abs() > f32::EPSILON {
                        resized_widths.push((hr.col_i, new_w));
                    }
                }
            } else if resize_resp.drag_stopped()
                && resize_anchor
                    .as_ref()
                    .is_some_and(|a| a.col_id == hr.col_id)
            {
                resize_anchor = None;
            }
        }
    }
    if !ui.ctx().input(|i| i.pointer.primary_down()) {
        resize_anchor = None;
    }
    ui.ctx().data_mut(|d| match resize_anchor {
        Some(a) => {
            d.insert_temp(anchor_id, a);
        }
        None => d.remove::<ResizeAnchor>(anchor_id),
    });

    for (c_idx, hr) in header_rects.iter().enumerate() {
        let left_pad = if c_idx > 0 && has_right_resize[c_idx - 1] {
            RESIZE_HALF_HIT
        } else {
            0.0
        };
        let right_pad = if has_right_resize[c_idx] {
            RESIZE_HALF_HIT
        } else {
            0.0
        };
        let cell_rect = egui::Rect::from_min_max(
            egui::pos2(hr.rect.left() + left_pad, hr.rect.top()),
            egui::pos2(hr.rect.right() - right_pad, hr.rect.bottom()),
        )
        .intersect(table_bounds);
        if !cell_rect.is_positive() {
            continue;
        }
        let hdr_resp = ui.interact(
            cell_rect,
            ui.make_persistent_id(("col_hdr_drag", &hr.col_id)),
            egui::Sense::click_and_drag(),
        );
        if hdr_resp.hovered() && dragging_col_id.is_none() && !any_resize_active {
            ui.painter().rect_filled(
                hr.rect.intersect(table_bounds),
                2.0,
                tokens.accent.gamma_multiply(0.08),
            );
        }
        if hdr_resp.drag_started() && !any_resize_active {
            *dragging_col_id = Some(hr.col_id.clone());
        } else if hdr_resp.clicked() && dragging_col_id.is_none() && !any_resize_active {
            outcome.sort_col_idx = Some(hr.col_i);
        }
        let hdr_resp = if any_resize_active {
            hdr_resp
        } else {
            hdr_resp.on_hover_text(
                "Click to sort (Shift+Click multi-sort) • Drag header to reorder • Right-click to toggle columns",
            )
        };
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
                    let resp =
                        ui.add_enabled(can_toggle, egui::Checkbox::new(&mut checked, label));
                    if resp.changed() {
                        toggle_col_idx = Some(idx);
                    }
                }
            });
            ui.separator();
            if ui.button("Customize Columns...").clicked() {
                outcome.open_columns_dlg = true;
                ui.close();
            }
            if ui.button("Reset Columns").clicked() {
                outcome.reset_columns = true;
                ui.close();
            }
        });
    }

    if let Some(drag_id) = dragging_col_id.clone() {
        if let Some(from_vis_idx) = header_rects.iter().position(|hr| hr.col_id == drag_id) {
            let pointer_pos = ui
                .ctx()
                .input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
            let primary_down = ui.ctx().input(|i| i.pointer.primary_down());
            let target_vis_idx = pointer_pos
                .map(|pos| {
                    header_rects
                        .iter()
                        .position(|hr| pos.x < hr.rect.center().x)
                        .unwrap_or(header_rects.len())
                })
                .unwrap_or(from_vis_idx);

            if primary_down {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                let src_rect = header_rects[from_vis_idx].rect.intersect(table_bounds);
                ui.painter()
                    .rect_filled(src_rect, 2.0, tokens.accent.gamma_multiply(0.18));

                if target_vis_idx != from_vis_idx && target_vis_idx != from_vis_idx + 1 {
                    let line_x = if target_vis_idx < header_rects.len() {
                        header_rects[target_vis_idx].rect.left()
                    } else {
                        header_rects
                            .last()
                            .map(|hr| hr.rect.right())
                            .unwrap_or(table_bounds.right())
                    }
                    .clamp(table_bounds.left(), table_bounds.right());
                    ui.painter().vline(
                        line_x,
                        header_rects[from_vis_idx].rect.y_range(),
                        egui::Stroke::new(2.5, tokens.accent),
                    );
                }

                if let Some(pos) = pointer_pos {
                    let ghost_painter = ui.ctx().layer_painter(egui::LayerId::new(
                        egui::Order::Tooltip,
                        egui::Id::unique("col_drag_ghost"),
                    ));
                    let label = &header_rects[from_vis_idx].label;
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
                *dragging_col_id = None;
                if target_vis_idx != from_vis_idx && target_vis_idx != from_vis_idx + 1 {
                    reordered_col = Some((from_vis_idx, target_vis_idx));
                }
            }
        } else {
            *dragging_col_id = None;
        }
    }

    for (col_i, new_w) in resized_widths {
        if let Some(def) = column_defs.get_mut(col_i) {
            def.width = new_w;
            outcome.ui_changed = true;
        }
    }
    if let Some((from_vis, target_vis)) = reordered_col {
        let vis_indices: Vec<usize> = visible_cols.iter().map(|vc| vc.col_i).collect();
        if reorder_visible_column(column_defs, &vis_indices, from_vis, target_vis) {
            outcome.ui_changed = true;
        }
    }
    if let Some(idx) = toggle_col_idx
        && let Some(def) = column_defs.get_mut(idx)
    {
        def.visible = !def.visible;
        outcome.ui_changed = true;
    }

    outcome
}

fn reorder_visible_column(
    defs: &mut Vec<ColumnDef>,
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
}

