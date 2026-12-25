use std::path::Path;

use eframe::egui;

use crate::core::export::{
    ExportFormat, ExportOutput, ExportRenderContext, default_export_configs_dir,
    export_metadata_partitioned, export_script_presets, load_export_templates,
    render_metadata_export_output, write_export_output_to_path,
};
use crate::core::i18n::Strings;
use crate::ui::KrateApp;

pub(super) fn show_metadata_tab(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    close_clicked: &mut bool,
) {
    let mut save_export_clicked = false;

    ui.horizontal(|ui| {
        ui.label(s.lbl_export_format);
        egui::ComboBox::from_id_salt("export_fmt_combo")
            .selected_text(app.dialogs.export.format.label())
            .show_ui(ui, |ui| {
                for fmt in [
                    ExportFormat::Csv,
                    ExportFormat::Json,
                    ExportFormat::Html,
                    ExportFormat::Txt,
                    ExportFormat::Xml,
                    ExportFormat::CustomTemplate,
                ] {
                    ui.selectable_value(&mut app.dialogs.export.format, fmt, fmt.label());
                }
            });
    });

    if app.dialogs.export.format == ExportFormat::CustomTemplate {
        render_custom_template_controls(app, s, ui);
    }

    let targets = app.ws.target_tracks_for_tool();
    let working_dir_buf = app.settings.last_folder.as_deref().map(Path::new);
    let ectx = ExportRenderContext::from_visible_columns(working_dir_buf, &app.settings.column_defs);
    let output = render_metadata_export_output(
        &targets,
        app.dialogs.export.format,
        &app.dialogs.export.custom_header,
        &app.dialogs.export.custom_row,
        &app.dialogs.export.custom_footer,
        &ectx,
    );
    let preview_head: String = output.content.lines().take(28).collect::<Vec<_>>().join("\n");
    let has_targets = !targets.is_empty();

    ui.separator();
    ui.label(s.lbl_preview_output);
    egui::ScrollArea::vertical()
        .id_salt("export_preview_scroll")
        .max_height(220.0)
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut preview_head.clone())
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY)
                    .interactive(false),
            );
        });

    ui.separator();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(has_targets, egui::Button::new(s.btn_save_file))
            .clicked()
        {
            save_export_clicked = true;
        }
        if ui.button(s.btn_close).clicked() {
            *close_clicked = true;
        }
    });

    if save_export_clicked {
        save_metadata_export_to_disk(app, &output);
    }
}

fn render_custom_template_controls(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Script presets:");
        for &(label, script) in export_script_presets() {
            if ui.small_button(label).clicked() {
                app.dialogs.export.custom_header.clear();
                app.dialogs.export.custom_footer.clear();
                app.dialogs.export.custom_row = script.to_string();
            }
        }
        if !app.dialogs.export_templates.is_empty() {
            ui.menu_button("User .mte Templates", |ui| {
                for (name, tpl) in app.dialogs.export_templates.clone() {
                    if ui.button(&name).clicked() {
                        app.dialogs.export.custom_header.clear();
                        app.dialogs.export.custom_footer.clear();
                        app.dialogs.export.custom_row = tpl;
                        ui.close();
                    }
                }
            });
        }
        if ui.small_button("Save .mte...").clicked() {
            let dir = default_export_configs_dir();
            let _ = std::fs::create_dir_all(&dir);
            if let Some(p) = rfd::FileDialog::new()
                .set_directory(&dir)
                .set_file_name("custom.mte")
                .add_filter("Mp3tag Export Template", &["mte", "txt"])
                .save_file()
            {
                let _ = std::fs::write(&p, &app.dialogs.export.custom_row);
                app.dialogs.export_templates = load_export_templates(None);
            }
        }
        if ui.small_button("Reload").clicked() {
            app.dialogs.export_templates = load_export_templates(None);
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.dialogs.export.per_file, "One file per:");
        ui.add_enabled(
            app.dialogs.export.per_file,
            egui::TextEdit::singleline(&mut app.dialogs.export.per_file_expr).desired_width(220.0),
        );
        ui.checkbox(&mut app.dialogs.export.append, "Append");
    });
    egui::Grid::new("export_custom_grid").num_columns(2).show(ui, |ui| {
        ui.label(s.lbl_custom_header);
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.export.custom_header).desired_width(440.0),
        );
        ui.end_row();
        ui.label("Template / $loop() script:");
        ui.add(
            egui::TextEdit::multiline(&mut app.dialogs.export.custom_row)
                .font(egui::TextStyle::Monospace)
                .desired_rows(4)
                .desired_width(440.0),
        );
        ui.end_row();
        ui.label(s.lbl_custom_footer);
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.export.custom_footer).desired_width(440.0),
        );
        ui.end_row();
    });
}

fn save_metadata_export_to_disk(app: &mut KrateApp, output: &ExportOutput) {
    if app.dialogs.export.format == ExportFormat::CustomTemplate && app.dialogs.export.per_file {
        let targets = app.ws.target_tracks_for_tool();
        match export_metadata_partitioned(
            &targets,
            &output.content,
            &app.dialogs.export.per_file_expr,
            app.dialogs.export.append,
        ) {
            Ok(written) => {
                app.status_message =
                    format!("Exported {} file(s) per directory/group.", written.len());
            }
            Err(e) => {
                app.status_message = format!("Export failed: {e}");
            }
        }
        return;
    }

    let default_name = output
        .suggested_filename
        .clone()
        .unwrap_or_else(|| format!("export.{}", app.dialogs.export.format.ext()));
    let ext = Path::new(&default_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_else(|| app.dialogs.export.format.ext());
    let mut dlg = rfd::FileDialog::new()
        .set_file_name(&default_name)
        .add_filter("Export", &[ext]);
    if let Some(last) = &app.settings.last_folder {
        let p = Path::new(last);
        if p.exists() {
            dlg = dlg.set_directory(p);
        }
    }
    if let Some(save_path) = dlg.save_file() {
        match write_export_output_to_path(&save_path, output, app.dialogs.export.append) {
            Ok(()) => {
                app.status_message = format!("Exported metadata: {}", save_path.display());
            }
            Err(e) => {
                app.status_message = e;
            }
        }
    }
}

