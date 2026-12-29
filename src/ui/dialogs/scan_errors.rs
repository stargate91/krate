use eframe::egui;

use crate::ui::dialogs::{dialog_footer, dialog_scroll_box, dialog_shell};
use crate::ui::{ActiveDialog, KrateApp};

pub fn show_scan_errors_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut clear_log = false;
    dialog_shell(
        ctx,
        app,
        "krate_scan_errors_v2",
        s.dlg_scan_err_title,
        &mut open,
        [660.0, 400.0],
        [480.0, 280.0],
        |app, ui| {
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui.button(s.btn_clear_log).clicked() {
                    clear_log = true;
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        },
        |app, ui| {
            ui.label(format!(
                "{} {}",
                app.scan_error_log.len(),
                s.lbl_scan_err_suffix
            ));
            ui.add_space(4.0);
            dialog_scroll_box(ui, "scan_errors_scroll", |ui| {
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
        },
    );

    if clear_log {
        app.scan_error_log.clear();
    }
    if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

