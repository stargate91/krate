use eframe::egui;

use crate::ui::dialogs::dialog_footer;
use crate::ui::scrollbar::krate_scroll_vertical;
use crate::ui::{ActiveDialog, KrateApp};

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
            krate_scroll_vertical(ui, "scan_errors_scroll", Some(300.0), |ui| {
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
                                    .color(rack_ui::theme_tokens(ui.ctx()).danger),
                            );
                            ui.end_row();
                        }
                    });
            });
            ui.separator();
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui.button(s.btn_clear_log).clicked() {
                    app.scan_error_log.clear();
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

