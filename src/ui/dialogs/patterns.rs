use std::path::PathBuf;

use eframe::egui;

use crate::core::pattern::{preview_filename_to_tag, preview_tag_to_filename};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

pub fn show_tag_to_filename(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_rename = false;

    egui::Window::new(s.dlg_t2f_title)
        .open(&mut open)
        .default_width(700.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.label(s.dlg_t2f_pattern_help);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.settings.tag_to_filename_pattern)
                        .desired_width(360.0),
                );
                ui.checkbox(&mut app.settings.pad_track_in_pattern, s.dlg_t2f_pad_track);
            });

            ui.horizontal_wrapped(|ui| {
                ui.label(s.dlg_presets);
                for preset in [
                    "%track% - %artist% - %title%",
                    "%track% - %title%",
                    "%artist% - %title%",
                    "%artist%/%album%/%track% - %title%",
                ] {
                    if ui.small_button(preset).clicked() {
                        app.settings.tag_to_filename_pattern = preset.to_string();
                    }
                }
            });

            ui.separator();
            let targets = app.target_tracks_for_tool();
            let previews = preview_tag_to_filename(
                &targets,
                &app.settings.tag_to_filename_pattern,
                app.settings.pad_track_in_pattern,
            );
            let changed_count = previews
                .iter()
                .filter(|p| p.changed && p.error.is_none())
                .count();
            let error_count = previews.iter().filter(|p| p.error.is_some()).count();

            ui.label(format!(
                "Live preview ({} files, {} to rename, {} errors/collisions):",
                previews.len(),
                changed_count,
                error_count
            ));

            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                egui::Grid::new("t2f_preview_grid")
                    .striped(true)
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.strong(s.dlg_t2f_old_name);
                        ui.strong(s.dlg_t2f_new_name);
                        ui.end_row();
                        for row in previews.iter().take(200) {
                            ui.label(&row.old_name);
                            if let Some(err) = &row.error {
                                ui.label(
                                    egui::RichText::new(format!("{} ({err})", row.new_name))
                                        .color(egui::Color32::from_rgb(225, 80, 80)),
                                );
                            } else if row.changed {
                                ui.label(
                                    egui::RichText::new(&row.new_name)
                                        .color(egui::Color32::from_rgb(100, 200, 130)),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(&row.new_name)
                                        .color(ui.visuals().weak_text_color()),
                                );
                            }
                            ui.end_row();
                        }
                    });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        changed_count > 0 && error_count == 0 && !app.worker_status.renaming,
                        egui::Button::new(format!("{} ({changed_count})", s.dlg_t2f_rename_btn)),
                    )
                    .clicked()
                {
                    should_rename = true;
                }
                if error_count > 0 {
                    ui.label(
                        egui::RichText::new(s.dlg_t2f_fix_collisions)
                            .small()
                            .color(egui::Color32::from_rgb(225, 80, 80)),
                    );
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if should_rename {
        let targets = app.target_tracks_for_tool();
        let previews = preview_tag_to_filename(
            &targets,
            &app.settings.tag_to_filename_pattern,
            app.settings.pad_track_in_pattern,
        );
        let jobs: Vec<(u64, PathBuf, String)> = previews
            .into_iter()
            .filter(|p| p.changed && p.error.is_none())
            .filter_map(|p| {
                app.track_index_by_id
                    .get(&p.track_id)
                    .map(|&idx| (p.track_id, app.tracks[idx].path.clone(), p.new_name))
            })
            .collect();
        if !jobs.is_empty() {
            app.worker_status.renaming = true;
            app.status_message = format!("Renaming {} file(s)...", jobs.len());
            app.worker.send(WorkerCommand::RenameTracks { jobs });
        }
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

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
            ui.add(
                egui::TextEdit::singleline(&mut app.settings.filename_to_tag_pattern)
                    .desired_width(440.0),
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
            match preview_filename_to_tag(&targets, &app.settings.filename_to_tag_pattern) {
                Ok(previews) => {
                    let matched_count = previews.iter().filter(|p| p.matched).count();
                    ui.label(format!(
                        "Live preview ({matched_count}/{} files matched):",
                        previews.len()
                    ));

                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        egui::Grid::new("f2t_preview_grid")
                            .striped(true)
                            .num_columns(2)
                            .show(ui, |ui| {
                                ui.strong(s.col_filename);
                                ui.strong(s.dlg_f2t_extracted);
                                ui.end_row();
                                for row in previews.iter().take(200) {
                                    ui.label(&row.file_name);
                                    if row.matched {
                                        let summary: Vec<String> = row
                                            .updates
                                            .iter()
                                            .map(|(k, _, new_v)| {
                                                format!("{}: \"{}\"", s.field_label(*k), new_v)
                                            })
                                            .collect();
                                        ui.label(
                                            egui::RichText::new(summary.join("  |  "))
                                                .color(egui::Color32::from_rgb(100, 200, 130)),
                                        );
                                    } else {
                                        ui.label(
                                            egui::RichText::new(s.dlg_f2t_no_match)
                                                .color(ui.visuals().weak_text_color()),
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                    });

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
        let targets = app.target_tracks_for_tool();
        if let Ok(previews) =
            preview_filename_to_tag(&targets, &app.settings.filename_to_tag_pattern)
        {
            let matched_ids: Vec<u64> = previews
                .iter()
                .filter(|p| p.matched)
                .map(|p| p.track_id)
                .collect();
            let before = app.capture_snapshots(&matched_ids);
            let mut applied = 0usize;
            for p in previews {
                if !p.matched {
                    continue;
                }
                if let Some(&idx) = app.track_index_by_id.get(&p.track_id) {
                    for (k, _, new_v) in p.updates {
                        app.tracks[idx].current_tags.set(k, new_v);
                    }
                    applied += 1;
                }
            }
            app.push_tag_history(s.hist_f2t, before, None);
            app.editor_sync_needed = true;
            app.view_dirty = true;
            app.sort_needed = true;
            app.status_message =
                format!("Updated tags on {applied} track(s) from filename (Ctrl+S to save).");
        }
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
