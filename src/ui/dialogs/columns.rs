use eframe::egui;

use crate::core::settings::ColumnDef;
use crate::ui::icons::{IconKind, small_icon_button};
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
    egui::Window::new(s.dlg_cols_title)
        .open(&mut open)
        .default_width(760.0)
        .resizable(true)
        .show(ctx, |ui| {
            let len = app.settings.column_defs.len();
            let mut swap_action: Option<(usize, usize)> = None;
            let mut delete_idx: Option<usize> = None;

            ui.horizontal(|ui| {
                ui.strong("Visible / Title");
                ui.add_space(45.0);
                ui.strong("Value Format");
                ui.add_space(55.0);
                ui.strong("Edit Field");
                ui.add_space(28.0);
                ui.strong("Sort by");
                ui.add_space(50.0);
                ui.strong("Num");
            });

            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for idx in 0..len {
                    let col = &mut app.settings.column_defs[idx];
                    let is_dirty_col = col.builtin_id == Some(crate::core::settings::ColumnId::Dirty);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut col.visible, "");
                        if let Some(id) = col.builtin_id {
                            ui.add_sized([95.0, 20.0], egui::Label::new(s.column_label(id)));
                        } else {
                            ui.add(egui::TextEdit::singleline(&mut col.name).desired_width(95.0));
                        }
                        if is_dirty_col {
                            ui.add_sized([130.0, 20.0], egui::Label::new("(status indicator)"));
                        } else {
                            ui.add(
                                egui::TextEdit::singleline(&mut col.value_pattern)
                                    .desired_width(130.0),
                            );
                        }
                        let mut ef = col.edit_field.clone().unwrap_or_default();
                        if ui
                            .add_enabled(
                                !is_dirty_col,
                                egui::TextEdit::singleline(&mut ef)
                                    .desired_width(80.0)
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
                                    .desired_width(95.0)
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
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if col.builtin_id.is_none()
                                && small_icon_button(ui, IconKind::Clear, true).clicked()
                            {
                                delete_idx = Some(idx);
                            }
                            if small_icon_button(ui, IconKind::ArrowDown, idx + 1 < len).clicked()
                            {
                                swap_action = Some((idx, idx + 1));
                            }
                            if small_icon_button(ui, IconKind::ArrowUp, idx > 0).clicked() {
                                swap_action = Some((idx, idx - 1));
                            }
                        });
                    });
                }
            });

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
                        .desired_width(95.0)
                        .hint_text("Title (e.g. BPM)"),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.columns.new_value)
                        .desired_width(135.0)
                        .hint_text("Value (e.g. %bpm%)"),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.columns.new_edit)
                        .desired_width(80.0)
                        .hint_text("Field (e.g. BPM)"),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.columns.new_sort)
                        .desired_width(95.0)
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
                        id: format!("custom:{}:{}", name.to_ascii_lowercase(), app.settings.column_defs.len()),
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
            ui.horizontal(|ui| {
                if ui.button(s.btn_reset_defaults).clicked() {
                    app.settings.reset_columns();
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

pub fn show_scan_errors_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    egui::Window::new(s.dlg_scan_err_title)
        .open(&mut open)
        .default_width(640.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.label(format!(
                "{} {}",
                app.scan_error_log.len(),
                s.lbl_scan_err_suffix
            ));
            ui.separator();
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                egui::Grid::new("scan_errors_grid")
                    .striped(true)
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.strong(s.col_path);
                        ui.strong(s.col_error);
                        ui.end_row();
                        for (path, err) in &app.scan_error_log {
                            ui.label(path.display().to_string());
                            ui.label(
                                egui::RichText::new(err)
                                    .color(egui::Color32::from_rgb(225, 80, 80)),
                            );
                            ui.end_row();
                        }
                    });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(s.btn_clear_log).clicked() {
                    app.scan_error_log.clear();
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
