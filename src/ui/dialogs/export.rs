use std::path::Path;

use eframe::egui;

use crate::core::export::{
    ExportFormat, ExportOutput, ExportRenderContext, PlaylistFormat, default_export_configs_dir,
    export_metadata_partitioned, export_script_presets, load_export_templates,
    render_export_script_with_context, render_metadata_export_with_context, render_playlist,
    render_playlist_bytes,
};
use crate::ui::{ActiveDialog, KrateApp};

pub struct ExportDialogState {
    pub tab: usize,
    pub playlist_opts: crate::core::export::PlaylistOptions,
    pub format: ExportFormat,
    pub custom_header: String,
    pub custom_row: String,
    pub custom_footer: String,
    pub per_file: bool,
    pub per_file_expr: String,
    pub append: bool,
}

impl Default for ExportDialogState {
    fn default() -> Self {
        Self {
            tab: 0,
            playlist_opts: Default::default(),
            format: ExportFormat::Csv,
            custom_header: "Artist\tAlbum\tTrack\tTitle\n".to_string(),
            custom_row: "%artist%\t%album%\t%track%\t%title%\n".to_string(),
            custom_footer: String::new(),
            per_file: false,
            per_file_expr: "%_folderpath%export.txt".to_string(),
            append: false,
        }
    }
}

pub fn show_export_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;

    egui::Window::new(s.dlg_export_title)
        .open(&mut open)
        .default_width(720.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.dialogs.export.tab, 0, s.tab_playlist);
                ui.selectable_value(&mut app.dialogs.export.tab, 1, s.tab_metadata_export);
            });
            ui.separator();

            let mut save_playlist_clicked = false;
            let mut save_export_clicked = false;
            let mut export_content_to_save: Option<String> = None;
            let mut close_clicked = false;

            if app.dialogs.export.tab == 0 {
                ui.horizontal(|ui| {
                    ui.label(s.lbl_playlist_format);
                    egui::ComboBox::from_id_salt("playlist_fmt_combo")
                        .selected_text(app.dialogs.export.playlist_opts.format.label())
                        .show_ui(ui, |ui| {
                            for fmt in [
                                PlaylistFormat::M3u8,
                                PlaylistFormat::M3u,
                                PlaylistFormat::Pls,
                            ] {
                                ui.selectable_value(
                                    &mut app.dialogs.export.playlist_opts.format,
                                    fmt,
                                    fmt.label(),
                                );
                            }
                        });
                });
                ui.checkbox(
                    &mut app.dialogs.export.playlist_opts.relative_paths,
                    s.lbl_relative_paths,
                );
                if app.dialogs.export.playlist_opts.format == PlaylistFormat::M3u {
                    ui.checkbox(
                        &mut app.dialogs.export.playlist_opts.ansi_encoding_for_m3u,
                        "Write M3U using Windows-1252 / ANSI encoding",
                    );
                }
                ui.horizontal(|ui| {
                    ui.label(s.lbl_title_template);
                    ui.add(
                        egui::TextEdit::singleline(
                            &mut app.dialogs.export.playlist_opts.title_template,
                        )
                        .desired_width(300.0),
                    );
                });

                let targets = app.target_tracks_for_tool();
                let preview_dir = targets
                    .first()
                    .and_then(|t| t.path.parent())
                    .unwrap_or_else(|| Path::new("."));
                let dummy_pl = preview_dir.join(format!(
                    "playlist.{}",
                    app.dialogs.export.playlist_opts.format.ext()
                ));
                let preview =
                    render_playlist(&targets, &dummy_pl, &app.dialogs.export.playlist_opts);
                let preview_head: String = preview.lines().take(24).collect::<Vec<_>>().join("\n");
                let has_targets = !targets.is_empty();

                ui.separator();
                ui.label(s.lbl_preview_output);
                egui::ScrollArea::vertical()
                    .id_salt("playlist_preview_scroll")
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
                    ui.label("Batch per-folder name:");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.settings.playlist_batch_pattern)
                            .desired_width(200.0)
                            .hint_text("%album%.m3u8"),
                    );
                    if ui
                        .add_enabled(
                            has_targets,
                            egui::Button::new("Generate Per-Folder (Ctrl+Shift+P)"),
                        )
                        .clicked()
                    {
                        app.batch_generate_playlists_selected();
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(has_targets, egui::Button::new(s.btn_save_file))
                        .clicked()
                    {
                        save_playlist_clicked = true;
                    }
                    if ui.button(s.btn_close).clicked() {
                        close_clicked = true;
                    }
                });
            } else {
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
                            egui::TextEdit::singleline(&mut app.dialogs.export.per_file_expr)
                                .desired_width(220.0),
                        );
                        ui.checkbox(&mut app.dialogs.export.append, "Append");
                    });
                    egui::Grid::new("export_custom_grid").num_columns(2).show(ui, |ui| {
                        ui.label(s.lbl_custom_header);
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.export.custom_header)
                                .desired_width(440.0),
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
                            egui::TextEdit::singleline(&mut app.dialogs.export.custom_footer)
                                .desired_width(440.0),
                        );
                        ui.end_row();
                    });
                }

                let targets = app.target_tracks_for_tool();
                let working_dir_buf = app.settings.last_folder.as_deref().map(Path::new);
                let visible_cols: Vec<_> = app
                    .settings
                    .column_defs
                    .iter()
                    .filter(|c| c.visible && c.builtin_id != Some(crate::core::settings::ColumnId::Dirty))
                    .collect();
                let ectx = ExportRenderContext {
                    working_dir: working_dir_buf,
                    export_target_dir: working_dir_buf,
                    column_headers: visible_cols.iter().map(|c| c.name.clone()).collect(),
                    column_patterns: visible_cols.iter().map(|c| c.value_pattern.clone()).collect(),
                };
                let mut export_output: Option<ExportOutput> = None;
                let content = if app.dialogs.export.format == ExportFormat::CustomTemplate
                    && (app.dialogs.export.custom_row.to_ascii_lowercase().contains("$loop(")
                        || app
                            .dialogs
                            .export.custom_row
                            .to_ascii_lowercase()
                            .contains("$filename(")
                        || app
                            .dialogs
                            .export.custom_header
                            .to_ascii_lowercase()
                            .contains("$loop("))
                {
                    let mut script = String::new();
                    if !app.dialogs.export.custom_header.is_empty() {
                        script.push_str(&app.dialogs.export.custom_header);
                        if !script.ends_with('\n') {
                            script.push('\n');
                        }
                    }
                    script.push_str(&app.dialogs.export.custom_row);
                    if !app.dialogs.export.custom_footer.is_empty() {
                        if !script.ends_with('\n') {
                            script.push('\n');
                        }
                        script.push_str(&app.dialogs.export.custom_footer);
                    }
                    let out = render_export_script_with_context(&targets, &script, &ectx);
                    let c = out.content.clone();
                    export_output = Some(out);
                    c
                } else {
                    render_metadata_export_with_context(
                        &targets,
                        app.dialogs.export.format,
                        &app.dialogs.export.custom_header,
                        &app.dialogs.export.custom_row,
                        &app.dialogs.export.custom_footer,
                        &ectx,
                    )
                };
                let preview_head: String = content.lines().take(28).collect::<Vec<_>>().join("\n");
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
                        export_content_to_save = Some(content);
                    }
                    if ui.button(s.btn_close).clicked() {
                        close_clicked = true;
                    }
                });

                if save_export_clicked && let Some(content) = export_content_to_save {
                    if app.dialogs.export.format == ExportFormat::CustomTemplate
                        && app.dialogs.export.per_file
                    {
                        match export_metadata_partitioned(
                            &targets,
                            &content,
                            &app.dialogs.export.per_file_expr,
                            app.dialogs.export.append,
                        ) {
                            Ok(written) => {
                                app.status_message = format!(
                                    "Exported {} file(s) per directory/group.",
                                    written.len()
                                );
                            }
                            Err(e) => {
                                app.status_message = format!("Export failed: {e}");
                            }
                        }
                    } else {
                        let default_name = export_output
                            .as_ref()
                            .and_then(|o| o.suggested_filename.clone())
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
                            let write_res = if app.dialogs.export.append && save_path.exists() {
                                use std::io::Write;
                                std::fs::OpenOptions::new()
                                    .append(true)
                                    .open(&save_path)
                                    .and_then(|mut f| f.write_all(content.as_bytes()))
                            } else if let Some(out) = export_output {
                                std::fs::write(&save_path, out.to_bytes())
                            } else {
                                std::fs::write(&save_path, content)
                            };
                            match write_res {
                                Ok(()) => {
                                    app.status_message =
                                        format!("Exported metadata: {}", save_path.display());
                                }
                                Err(e) => {
                                    app.status_message = format!("Export failed: {e}");
                                }
                            }
                        }
                    }
                }
            }

            if save_playlist_clicked {
                let ext = app.dialogs.export.playlist_opts.format.ext();
                let mut dlg = rfd::FileDialog::new()
                    .set_file_name(format!("playlist.{ext}"))
                    .add_filter("Playlist", &[ext]);
                if let Some(last) = &app.settings.last_folder {
                    let p = Path::new(last);
                    if p.exists() {
                        dlg = dlg.set_directory(p);
                    }
                }
                if let Some(save_path) = dlg.save_file() {
                    let targets = app.target_tracks_for_tool();
                    let bytes = render_playlist_bytes(
                        &targets,
                        &save_path,
                        &app.dialogs.export.playlist_opts,
                    );
                    match std::fs::write(&save_path, bytes) {
                        Ok(()) => {
                            app.status_message = format!("Saved playlist: {}", save_path.display());
                        }
                        Err(e) => {
                            app.status_message = format!("Failed to save playlist: {e}");
                        }
                    }
                }
            } else if close_clicked {
                app.dialogs.active = ActiveDialog::None;
            }
        });

    if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

