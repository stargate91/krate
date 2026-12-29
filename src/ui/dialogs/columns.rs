use eframe::egui;

use crate::core::settings::ColumnDef;
use crate::ui::dialogs::{dialog_footer, dialog_window};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::ui::{ActiveDialog, KrateApp};

#[derive(Default)]
pub struct ColumnsDialogState {
    pub new_name: String,
    pub new_value: String,
    pub new_edit: String,
    pub new_sort: String,
    pub new_numeric: bool,
}

pub fn show_columns_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    dialog_window(
        ctx,
        "columns_dialog_v2",
        s.dlg_cols_title,
        &mut open,
        [780.0, 480.0],
        [640.0, 340.0],
    )
    .show(ctx, |ui| {
        let len = app.settings.column_defs.len();
        let mut swap_action: Option<(usize, usize)> = None;
        let mut delete_idx: Option<usize> = None;

        let list_w = ui.available_width();
        let list_h = (ui.available_height() - 96.0).max(200.0);

        ui.allocate_ui_with_layout(
            egui::vec2(list_w, list_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let inner_w = ui.available_width();
                    let inner_h = ui.available_height().max(180.0);
                    ui.set_min_size(egui::vec2(inner_w, inner_h));
                    krate_scroll_vertical_fill(ui, "columns_list_scroll", inner_h, |ui| {
                        let grid_w = (ui.available_width() - 8.0).max(520.0);
                        let fixed_w = 24.0 + 26.0 + 82.0 + 68.0; // vis + num + order + spacing
                        let flex_w = (grid_w - fixed_w).max(340.0);
                        let title_w = (flex_w * 0.24).floor();
                        let val_w = (flex_w * 0.34).floor();
                        let edit_w = (flex_w * 0.21).floor();
                        let sort_w = (flex_w - title_w - val_w - edit_w).max(80.0);

                        egui::Grid::new("columns_editor_grid")
                            .striped(true)
                            .num_columns(7)
                            .spacing([8.0, 4.0])
                            .show(ui, |ui| {
                                ui.strong("Vis");
                                ui.strong("Title");
                                ui.strong("Value Format");
                                ui.strong("Edit Field");
                                ui.strong("Sort by");
                                ui.strong("Num");
                                ui.strong("Order");
                                ui.end_row();

                                for idx in 0..len {
                                    let col = &mut app.settings.column_defs[idx];
                                    let is_dirty_col = col.builtin_id
                                        == Some(crate::core::settings::ColumnId::Dirty);

                                    ui.checkbox(&mut col.visible, "");
                                    if let Some(id) = col.builtin_id {
                                        ui.add_sized(
                                            [title_w, 20.0],
                                            egui::Label::new(s.column_label(id)).truncate(),
                                        );
                                    } else {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut col.name)
                                                .desired_width(title_w),
                                        );
                                    }
                                    if is_dirty_col {
                                        ui.add_sized(
                                            [val_w, 20.0],
                                            egui::Label::new("(status indicator)").truncate(),
                                        );
                                    } else {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut col.value_pattern)
                                                .desired_width(val_w),
                                        );
                                    }
                                    let mut ef = col.edit_field.clone().unwrap_or_default();
                                    if ui
                                        .add_enabled(
                                            !is_dirty_col,
                                            egui::TextEdit::singleline(&mut ef)
                                                .desired_width(edit_w)
                                                .hint_text("read-only"),
                                        )
                                        .changed()
                                    {
                                        let trimmed = ef.trim().to_ascii_uppercase();
                                        col.edit_field = if trimmed.is_empty() {
                                            None
                                        } else {
                                            Some(trimmed)
                                        };
                                    }
                                    let mut sp = col.sort_pattern.clone().unwrap_or_default();
                                    if ui
                                        .add_enabled(
                                            !is_dirty_col,
                                            egui::TextEdit::singleline(&mut sp)
                                                .desired_width(sort_w)
                                                .hint_text("default"),
                                        )
                                        .changed()
                                    {
                                        let trimmed = sp.trim().to_string();
                                        col.sort_pattern = if trimmed.is_empty() {
                                            None
                                        } else {
                                            Some(trimmed)
                                        };
                                    }
                                    ui.checkbox(&mut col.numeric_sort, "");
                                    ui.horizontal(|ui| {
                                        if small_icon_button(ui, IconKind::ArrowUp, idx > 0)
                                            .clicked()
                                        {
                                            swap_action = Some((idx, idx - 1));
                                        }
                                        if small_icon_button(
                                            ui,
                                            IconKind::ArrowDown,
                                            idx + 1 < len,
                                        )
                                        .clicked()
                                        {
                                            swap_action = Some((idx, idx + 1));
                                        }
                                        if col.builtin_id.is_none()
                                            && small_icon_button(ui, IconKind::Clear, true)
                                                .clicked()
                                        {
                                            delete_idx = Some(idx);
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                    });
                });
            },
        );

        if let Some((a, b)) = swap_action {
            app.settings.column_defs.swap(a, b);
        }
        if let Some(idx) = delete_idx {
            app.settings.column_defs.remove(idx);
        }

        ui.separator();
        ui.strong("Add Custom Scripted Column:");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.columns.new_name)
                    .desired_width(110.0)
                    .hint_text("Title (e.g. BPM)"),
            );
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.columns.new_value)
                    .desired_width(170.0)
                    .hint_text("Value (e.g. %bpm%)"),
            );
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.columns.new_edit)
                    .desired_width(100.0)
                    .hint_text("Field (e.g. BPM)"),
            );
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.columns.new_sort)
                    .desired_width(105.0)
                    .hint_text("Sort by"),
            );
            ui.checkbox(&mut app.dialogs.columns.new_numeric, "Num");
            let can_add = !app.dialogs.columns.new_name.trim().is_empty()
                && !app.dialogs.columns.new_value.trim().is_empty();
            if ui.add_enabled(can_add, egui::Button::new("Add")).clicked() {
                let name = app.dialogs.columns.new_name.trim().to_string();
                let value_pattern = app.dialogs.columns.new_value.trim().to_string();
                let ef = app.dialogs.columns.new_edit.trim().to_ascii_uppercase();
                let sort_pat = app.dialogs.columns.new_sort.trim().to_string();
                app.settings.column_defs.push(ColumnDef {
                    id: format!(
                        "custom:{}:{}",
                        name.to_ascii_lowercase(),
                        app.settings.column_defs.len()
                    ),
                    name,
                    value_pattern,
                    edit_field: (!ef.is_empty()).then_some(ef),
                    sort_pattern: (!sort_pat.is_empty()).then_some(sort_pat),
                    numeric_sort: app.dialogs.columns.new_numeric,
                    visible: true,
                    width: 100.0,
                    builtin_id: None,
                });
                app.dialogs.columns.new_name.clear();
                app.dialogs.columns.new_value.clear();
                app.dialogs.columns.new_edit.clear();
                app.dialogs.columns.new_sort.clear();
                app.dialogs.columns.new_numeric = false;
            }
        });

        ui.separator();
        dialog_footer(ui, |ui| {
            if ui.button(s.btn_close).clicked() {
                app.dialogs.active = ActiveDialog::None;
            }
            if ui.button(s.btn_reset_defaults).clicked() {
                app.settings.reset_columns();
            }
        });
    });

    if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
