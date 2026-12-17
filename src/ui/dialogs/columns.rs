use eframe::egui;

use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, KrateApp};

pub fn show_columns_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    egui::Window::new(s.dlg_cols_title)
        .open(&mut open)
        .default_width(320.0)
        .resizable(false)
        .show(ctx, |ui| {
            let len = app.settings.columns.len();
            let mut swap_action: Option<(usize, usize)> = None;

            egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                for idx in 0..len {
                    ui.horizontal(|ui| {
                        let col = &mut app.settings.columns[idx];
                        ui.checkbox(&mut col.visible, s.column_label(col.id));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                app.settings.columns.swap(a, b);
            }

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
