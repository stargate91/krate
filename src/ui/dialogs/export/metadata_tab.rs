use std::path::Path;

use eframe::egui;

use crate::core::export::{
    ExportFormat, ExportOutput, ExportRenderContext, export_script_presets,
    render_metadata_export_output,
};
use crate::core::i18n::Strings;
use crate::ui::KrateApp;
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer, dialog_scroll_box};

fn cached_metadata_export<'a>(app: &'a mut KrateApp) -> &'a (ExportOutput, String) {
    let visible_col_key: Vec<(String, String)> = app
        .settings
        .ui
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
        app.settings.history.last_folder.clone(),
        visible_col_key,
    );
    let ws = &app.ws;
    let last_folder = app.settings.history.last_folder.as_deref();
    let col_defs = &app.settings.ui.column_defs;
    let fmt = app.dialogs.export.format;
    let hdr = &app.dialogs.export.custom_header;
    let row = &app.dialogs.export.custom_row;
    let ftr = &app.dialogs.export.custom_footer;
    app.dialogs.export.metadata_preview.get_or_compute(cache_key, || {
        let targets = ws.target_tracks_for_tool();
        let working_dir_buf = last_folder.map(Path::new);
        let ectx = ExportRenderContext::from_visible_columns(working_dir_buf, col_defs);
        let output = render_metadata_export_output(&targets, fmt, hdr, row, ftr, &ectx);
        let head: String = output.content.lines().take(28).collect::<Vec<_>>().join("\n");
        (output, head)
    })
}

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
    let preview_head = cached_metadata_export(app).1.clone();

    ui.separator();
    ui.label(s.lbl_preview_output);

    dialog_bottom_panel(ui, "export_meta_footer_panel", |ui| {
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
    });

    dialog_scroll_box(ui, "export_preview_scroll", |ui| {
        let mut preview_ro = preview_head;
        ui.add(
            egui::TextEdit::multiline(&mut preview_ro)
                .font(egui::TextStyle::Monospace)
                .desired_width(f32::INFINITY)
                .interactive(false),
        );
    });

    if save_export_clicked {
        let output = cached_metadata_export(app).0.clone();
        app.save_metadata_export_dialog(&output);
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
            let script = app.dialogs.export.custom_row.clone();
            app.save_export_template_dialog(&script);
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

