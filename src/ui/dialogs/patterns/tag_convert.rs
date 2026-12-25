use eframe::egui;

use crate::core::actions::resolve_directory_target_with_rules;
use crate::core::io::common_extended_field_suggestions;
use crate::core::model::FieldKey;
use crate::core::pattern::{
    decode_text_bytes_lossy, format_track_template, preview_filename_to_tag_any,
    preview_tag_to_filename_with_rules, preview_text_file_to_tag,
};
use crate::ui::dialogs::format_string_field;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use super::{
    ExtractedTrackUpdates, apply_extracted_tag_updates, dispatch_rename_jobs,
    render_extracted_tag_preview_grid,
};

pub fn show_filename_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    egui::Window::new(s.dlg_f2t_title)
        .open(&mut open)
        .default_width(700.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.label(s.dlg_f2t_pattern_help);
            format_string_field(
                ui,
                "f2t_fmt",
                &mut app.settings.filename_to_tag_pattern,
                420.0,
                &app.settings.pattern_history,
                &mut app.settings.favorite_patterns,
            );

            ui.horizontal_wrapped(|ui| {
                ui.label(s.dlg_presets);
                for preset in [
                    "%track% - %artist% - %title%",
                    "%track% - %title%",
                    "%artist% - %title%",
                    "%track%. %title%",
                    "%artist%/%album%/%track% - %title%",
                ] {
                    if ui.small_button(preset).clicked() {
                        app.settings.filename_to_tag_pattern = preset.to_string();
                    }
                }
            });

            ui.separator();
            let targets = app.target_tracks_for_tool();
            match preview_filename_to_tag_any(&targets, &app.settings.filename_to_tag_pattern) {
                Ok(previews) => {
                    let matched_count = previews.iter().filter(|p| p.matched).count();
                    ui.label(format!(
                        "Live preview ({matched_count}/{} files matched):",
                        previews.len()
                    ));

                    render_extracted_tag_preview_grid(
                        ui,
                        s,
                        "f2t_preview_grid",
                        260.0,
                        200,
                        previews
                            .iter()
                            .map(|r| (r.file_name.as_str(), r.matched, r.updates.as_slice())),
                        true,
                    );

                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                matched_count > 0,
                                egui::Button::new(format!(
                                    "{} ({matched_count})",
                                    s.dlg_f2t_apply_btn
                                )),
                            )
                            .clicked()
                        {
                            should_apply = true;
                        }
                        if ui.button(s.btn_close).clicked() {
                            app.dialogs.active = ActiveDialog::None;
                        }
                    });
                }
                Err(err) => {
                    ui.label(
                        egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)),
                    );
                }
            }
        });

    if should_apply {
        let pat = app.settings.filename_to_tag_pattern.clone();
        app.settings.record_pattern_history(&pat);
        let targets = app.target_tracks_for_tool();
        if let Ok(previews) =
            preview_filename_to_tag_any(&targets, &app.settings.filename_to_tag_pattern)
        {
            let rows: Vec<ExtractedTrackUpdates> = previews
                .into_iter()
                .filter(|p| p.matched)
                .map(|p| (p.track_id, p.updates))
                .collect();
            apply_extracted_tag_updates(
                app,
                rows,
                s.hist_f2t,
                "Updated tags from filename on",
            );
        }
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

pub fn show_text_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    egui::Window::new(s.dlg_text2tag_title)
        .open(&mut open)
        .default_width(720.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(s.dlg_text2tag_load_btn).clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Text / CSV", &["txt", "csv", "tsv", "log"])
                        .pick_file()
                {
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            app.dialogs.text_to_tag_content = decode_text_bytes_lossy(&bytes);
                        }
                        Err(e) => {
                            app.status_message = format!("Failed to read text file: {e}");
                        }
                    }
                }
                ui.label(s.dlg_text2tag_pattern_lbl);
                format_string_field(
                    ui,
                    "text2tag_fmt",
                    &mut app.settings.text_to_tag_pattern,
                    280.0,
                    &app.settings.pattern_history,
                    &mut app.settings.favorite_patterns,
                );
            });

            ui.add(
                egui::TextEdit::multiline(&mut app.dialogs.text_to_tag_content)
                    .desired_width(f32::INFINITY)
                    .desired_rows(5)
                    .hint_text(s.dlg_text2tag_paste_hint),
            );
            ui.separator();

            let targets = app.target_tracks_for_tool();
            match preview_text_file_to_tag(
                &targets,
                &app.dialogs.text_to_tag_content,
                &app.settings.text_to_tag_pattern,
            ) {
                Ok(previews) => {
                    let matched_count = previews.iter().filter(|p| p.matched).count();
                    ui.label(format!("Matched {matched_count}/{} lines:", previews.len()));

                    render_extracted_tag_preview_grid(
                        ui,
                        s,
                        "text2tag_preview_grid",
                        190.0,
                        150,
                        previews
                            .iter()
                            .map(|r| (r.file_name.as_str(), r.matched, r.updates.as_slice())),
                        false,
                    );

                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                matched_count > 0,
                                egui::Button::new(format!("{} ({matched_count})", s.dlg_f2t_apply_btn)),
                            )
                            .clicked()
                        {
                            should_apply = true;
                        }
                        if ui.button(s.btn_close).clicked() {
                            app.dialogs.active = ActiveDialog::None;
                        }
                    });
                }
                Err(err) => {
                    ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
                }
            }
        });

    if should_apply {
        let pat = app.settings.text_to_tag_pattern.clone();
        app.settings.record_pattern_history(&pat);
        let targets = app.target_tracks_for_tool();
        if let Ok(previews) = preview_text_file_to_tag(
            &targets,
            &app.dialogs.text_to_tag_content,
            &app.settings.text_to_tag_pattern,
        ) {
            let rows: Vec<ExtractedTrackUpdates> = previews
                .into_iter()
                .filter(|p| p.matched)
                .map(|p| (p.track_id, p.updates))
                .collect();
            apply_extracted_tag_updates(
                app,
                rows,
                s.hist_text_to_tag,
                "Applied text lines to",
            );
        }
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

pub fn show_tag_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    egui::Window::new(s.dlg_t2t_title)
        .open(&mut open)
        .default_width(700.0)
        .resizable(true)
        .show(ctx, |ui| {
            egui::Grid::new("t2t_inputs").num_columns(2).show(ui, |ui| {
                ui.label(s.dlg_t2t_target_lbl);
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("t2t_target_combo")
                        .width(150.0)
                        .selected_text(app.settings.t2t_target_field.as_str())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut app.settings.t2t_target_field,
                                "_FILENAME".to_string(),
                                "_FILENAME",
                            );
                            ui.selectable_value(
                                &mut app.settings.t2t_target_field,
                                "_DIRECTORY".to_string(),
                                "_DIRECTORY",
                            );
                            for fk in FieldKey::ALL {
                                let name = fk.upper_name();
                                ui.selectable_value(
                                    &mut app.settings.t2t_target_field,
                                    name.to_string(),
                                    name,
                                );
                            }
                            for &ext in common_extended_field_suggestions() {
                                ui.selectable_value(
                                    &mut app.settings.t2t_target_field,
                                    ext.to_string(),
                                    ext,
                                );
                            }
                        });
                    ui.add(
                        egui::TextEdit::singleline(&mut app.settings.t2t_target_field)
                            .desired_width(140.0),
                    );
                });
                ui.end_row();
                ui.label(s.dlg_t2t_pattern_lbl);
                format_string_field(
                    ui,
                    "t2t_fmt",
                    &mut app.settings.t2t_pattern,
                    340.0,
                    &app.settings.pattern_history,
                    &mut app.settings.favorite_patterns,
                );
                ui.end_row();
            });
            ui.separator();

            let targets = app.target_tracks_for_tool();
            let total = targets.len();
            let target_upper = app.settings.t2t_target_field.trim().to_ascii_uppercase();
            let filename_previews = if target_upper == "_FILENAME" {
                Some(preview_tag_to_filename_with_rules(
                    &targets,
                    &app.settings.t2t_pattern,
                    true,
                    &app.settings.filename_char_replacements,
                ))
            } else {
                None
            };
            let mut changed_rows = 0usize;

            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                egui::Grid::new("t2t_preview_grid")
                    .striped(true)
                    .num_columns(3)
                    .show(ui, |ui| {
                        ui.strong(s.col_file);
                        ui.strong(s.col_old);
                        ui.strong(s.col_new);
                        ui.end_row();
                        for (idx, tr) in targets.iter().enumerate() {
                            let (old_val, new_val, err_opt, changed) =
                                if let Some(fp) = &filename_previews {
                                    let row = &fp[idx];
                                    (
                                        row.old_name.clone(),
                                        row.new_name.clone(),
                                        row.error.clone(),
                                        row.changed && row.error.is_none(),
                                    )
                                } else if target_upper == "_DIRECTORY" {
                                    let old_dir = tr
                                        .path
                                        .parent()
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_default();
                                    let formatted = format_track_template(
                                        tr,
                                        idx + 1,
                                        total,
                                        &app.settings.t2t_pattern,
                                        true,
                                    );
                                    let new_dir = resolve_directory_target_with_rules(
                                        tr.path.parent().unwrap_or(std::path::Path::new("")),
                                        &formatted,
                                        &app.settings.filename_char_replacements,
                                    )
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_else(|| old_dir.clone());
                                    let ch = old_dir != new_dir;
                                    (old_dir, new_dir, None, ch)
                                } else {
                                    let ov = tr.current_tags.get_any(&app.settings.t2t_target_field);
                                    let nv = format_track_template(
                                        tr,
                                        idx + 1,
                                        total,
                                        &app.settings.t2t_pattern,
                                        true,
                                    );
                                    let ch = ov != nv;
                                    (ov, nv, None, ch)
                                };
                            if changed {
                                changed_rows += 1;
                            }
                            if idx < 180 {
                                ui.label(&tr.file_name);
                                ui.label(&old_val);
                                if let Some(err) = err_opt {
                                    ui.label(
                                        egui::RichText::new(format!("{new_val} ({err})"))
                                            .color(egui::Color32::from_rgb(225, 80, 80)),
                                    );
                                } else if changed {
                                    ui.label(
                                        egui::RichText::new(&new_val)
                                            .color(egui::Color32::from_rgb(100, 200, 130)),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new(&new_val)
                                            .color(ui.visuals().weak_text_color()),
                                    );
                                }
                                ui.end_row();
                            }
                        }
                    });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        changed_rows > 0 && !app.settings.t2t_target_field.trim().is_empty(),
                        egui::Button::new(format!("{} ({changed_rows})", s.btn_apply)),
                    )
                    .clicked()
                {
                    should_apply = true;
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if should_apply {
        let target_field = app.settings.t2t_target_field.trim().to_ascii_uppercase();
        let pattern = app.settings.t2t_pattern.clone();
        app.settings.record_pattern_history(&pattern);
        if target_field == "_FILENAME" {
            let refs = app.target_tracks_for_tool();
            let previews = preview_tag_to_filename_with_rules(
                &refs,
                &pattern,
                true,
                &app.settings.filename_char_replacements,
            );
            dispatch_rename_jobs(app, previews, None, false);
            app.dialogs.active = ActiveDialog::None;
            return;
        }
        if target_field == "_DIRECTORY" {
            let act = crate::core::actions::BatchAction::FormatAnyField {
                field_name: "_DIRECTORY".to_string(),
                template: pattern,
                pad_track: true,
            };
            let refs = app.target_tracks_for_tool();
            if let Ok(dir_jobs) = crate::core::actions::collect_directory_renames(&refs, &act)
                && !dir_jobs.is_empty()
            {
                app.worker_status.renaming = true;
                app.worker.send(WorkerCommand::RenameDirectories { jobs: dir_jobs });
            }
            app.dialogs.active = ActiveDialog::None;
            return;
        }
        let target_ids: Vec<u64> = app.target_tracks_for_tool().iter().map(|t| t.id).collect();
        let before = app.capture_snapshots(&target_ids);
        let total = target_ids.len();

        for (i, id) in target_ids.into_iter().enumerate() {
            if let Some(&idx) = app.track_index_by_id.get(&id) {
                let formatted = format_track_template(&app.tracks[idx], i + 1, total, &pattern, true);
                app.tracks[idx].current_tags.set_any(&target_field, formatted);
            }
        }
        app.push_tag_history(s.hist_t2t, before, None);
        app.editor_sync_needed = true;
        app.view_dirty = true;
        app.sort_needed = true;
        app.maybe_auto_save();
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

