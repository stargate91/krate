use std::path::Path;

use eframe::egui;

use crate::core::export::{
    ExportFormat, ExportOutput, ExportRenderContext, default_export_configs_dir,
    export_metadata_partitioned, export_script_presets, render_metadata_export_output,
    write_export_output_to_path,
};
use crate::core::i18n::Strings;
use crate::ui::KrateApp;
use crate::ui::dialogs::dialog_footer;
use crate::ui::scrollbar::krate_scroll_vertical_fill;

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

    let has_targets = !app.ws.visible_indices.is_empty() || !app.ws.selected_ids.is_empty();
    let visible_col_key: Vec<(String, String)> = app
        .settings
        .column_defs
        .iter()
        .filter(|c| c.visible)
        .map(|c| (c.name.clone(), c.value_pattern.clone()))
        .collect();
    let cache_key = (
        app.ui_rev,
        app.dialogs.export.format,
        app.dialogs.export.custom_header.clone(),
        app.dialogs.export.custom_row.clone(),
        app.dialogs.export.custom_footer.clone(),
        app.settings.last_folder.clone(),
        visible_col_key,
    );
    let preview_head = {
        let ws = &app.ws;
        let last_folder = app.settings.last_folder.as_deref();
        let col_defs = &app.settings.column_defs;
        let fmt = app.dialogs.export.format;
        let hdr = &app.dialogs.export.custom_header;
        let row = &app.dialogs.export.custom_row;
        let ftr = &app.dialogs.export.custom_footer;
        let (_out, head) = app.dialogs.metadata_preview.get_or_compute(cache_key.clone(), || {
            let targets = ws.target_tracks_for_tool();
            let working_dir_buf = last_folder.map(Path::new);
            let ectx = ExportRenderContext::from_visible_columns(working_dir_buf, col_defs);
            let output = render_metadata_export_output(&targets, fmt, hdr, row, ftr, &ectx);
            let head: String = output.content.lines().take(28).collect::<Vec<_>>().join("\n");
            (output, head)
        });
        head.clone()
    };

    ui.separator();
    ui.label(s.lbl_preview_output);
    let prev_w = ui.available_width();
    let prev_h = (ui.available_height() - 40.0).max(160.0);
    ui.allocate_ui_with_layout(
        egui::vec2(prev_w, prev_h),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let iw = ui.available_width();
                let ih = ui.available_height().max(140.0);
                ui.set_min_size(egui::vec2(iw, ih));
                krate_scroll_vertical_fill(ui, "export_preview_scroll", ih, |ui| {
                    let mut preview_ro = preview_head;
                    ui.add(
                        egui::TextEdit::multiline(&mut preview_ro)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .interactive(false),
                    );
                });
            });
        },
    );

    ui.separator();
    dialog_footer(ui, |ui| {
        if ui.button(s.btn_close).clicked() {
            *close_clicked = true;
        }
        if ui
            .add_enabled(has_targets, egui::Button::new(s.btn_save_file))
            .clicked()
        {
            save_export_clicked = true;
        }
    });

    if save_export_clicked {
        let output = {
            let ws = &app.ws;
            let last_folder = app.settings.last_folder.as_deref();
            let col_defs = &app.settings.column_defs;
            let fmt = app.dialogs.export.format;
            let hdr = &app.dialogs.export.custom_header;
            let row = &app.dialogs.export.custom_row;
            let ftr = &app.dialogs.export.custom_footer;
            app.dialogs
                .metadata_preview
                .get_or_compute(cache_key, || {
                    let targets = ws.target_tracks_for_tool();
                    let working_dir_buf = last_folder.map(Path::new);
                    let ectx = ExportRenderContext::from_visible_columns(working_dir_buf, col_defs);
                    let output = render_metadata_export_output(&targets, fmt, hdr, row, ftr, &ectx);
                    let head: String = output.content.lines().take(28).collect::<Vec<_>>().join("\n");
                    (output, head)
                })
                .0
                .clone()
        };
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
        if !app.definitions.export_templates.is_empty() {
            ui.menu_button("User Templates", |ui| {
                for (name, tpl) in app.definitions.export_templates.clone() {
                    if ui.button(&name).clicked() {
                        app.dialogs.export.custom_header.clear();
                        app.dialogs.export.custom_footer.clear();
                        app.dialogs.export.custom_row = tpl;
                        ui.close();
                    }
                }
            });
        }
        if ui.small_button("Save Template...").clicked() {
            let dir = default_export_configs_dir();
            if let Err(e) = std::fs::create_dir_all(&dir) {
                tracing::warn!(dir = %dir.display(), error = %e, "Failed creating export templates directory");
                app.status_message = format!("Failed creating export directory: {e}");
            } else if let Some(p) = rfd::FileDialog::new()
                .set_directory(&dir)
                .set_file_name("custom.txt")
                .add_filter("Export Template", &["txt"])
                .save_file()
            {
                match std::fs::write(&p, &app.dialogs.export.custom_row) {
                    Ok(()) => {
                        app.definitions.reload_export_templates();
                        app.status_message = format!("Saved export template: {}", p.display());
                    }
                    Err(e) => {
                        tracing::warn!(path = %p.display(), error = %e, "Failed saving export template");
                        app.status_message = format!("Failed saving export template: {e}");
                    }
                }
            }
        }
        if ui.small_button("Reload").clicked() {
            app.definitions.reload_export_templates();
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
                tracing::warn!(error = %e, "Partitioned metadata export failed");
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
                tracing::warn!(path = %save_path.display(), error = %e, "Failed writing metadata export file");
                app.status_message = format!("Export failed: {e}");
            }
        }
    }
}

