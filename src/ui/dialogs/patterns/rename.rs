use eframe::egui;

use crate::core::pattern::{
    preview_filename_to_filename_with_rules, preview_tag_to_filename_with_rules,
};
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer, dialog_window, format_string_field};
use crate::ui::{ActiveDialog, KrateApp};

use super::{dispatch_rename_jobs, render_rename_preview_grid};

pub fn show_tag_to_filename(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_rename = false;

    dialog_window(
        ctx,
        "tag_to_filename_v3",
        s.dlg_t2f_title,
        &mut open,
        [720.0, 460.0],
        [540.0, 340.0],
    )
    .show(ctx, |ui| {
            ui.label(s.dlg_t2f_pattern_help);
            ui.horizontal(|ui| {
                format_string_field(
                    ui,
                    "t2f_fmt",
                    &mut app.settings.patterns.tag_to_filename_pattern,
                    340.0,
                    &app.settings.history.pattern_history,
                    &mut app.settings.presets.favorite_patterns,
                );
                ui.checkbox(
                    &mut app.settings.patterns.pad_track_in_pattern,
                    s.dlg_t2f_pad_track,
                );
            });
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut app.settings.io.prune_empty_dirs_on_move,
                    s.dlg_t2f_prune_dirs,
                );
                ui.checkbox(
                    &mut app.settings.io.move_companion_files_on_rename,
                    "Move companion files (.jpg, .cue, .log, ...)",
                );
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
                        app.settings.patterns.tag_to_filename_pattern = preset.to_string();
                    }
                }
            });

            ui.separator();
            let cache_key = (
                app.ui_rev,
                app.settings.patterns.tag_to_filename_pattern.clone(),
                app.settings.patterns.pad_track_in_pattern,
                app.settings.io.filename_char_replacements.clone(),
            );
            let previews = {
                let ws = &app.ws;
                let pat = &app.settings.patterns.tag_to_filename_pattern;
                let pad = app.settings.patterns.pad_track_in_pattern;
                let rules = &app.settings.io.filename_char_replacements;
                app.dialogs.patterns.t2f_preview.get_or_compute(cache_key, || {
                    let targets = ws.target_tracks_for_tool();
                    preview_tag_to_filename_with_rules(&targets, pat, pad, rules)
                })
            };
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

            dialog_bottom_panel(ui, "t2f_footer_panel", |ui| {
                ui.horizontal(|ui| {
                    if error_count > 0 {
                        ui.label(
                            egui::RichText::new(s.dlg_t2f_fix_collisions)
                                .small()
                                .color(rack_ui::theme_tokens(ctx).danger),
                        );
                    }
                    dialog_footer(ui, |ui| {
                        if ui.button(s.btn_close).clicked() {
                            app.dialogs.active = ActiveDialog::None;
                        }
                        if ui
                            .add_enabled(
                                changed_count > 0 && error_count == 0 && !app.worker_status.renaming,
                                egui::Button::new(format!("{} ({changed_count})", s.dlg_t2f_rename_btn)),
                            )
                            .clicked()
                        {
                            should_rename = true;
                        }
                    });
                });
            });

            render_rename_preview_grid(ui, s, "t2f_preview_grid", previews);
        });

    if should_rename {
        let targets = app.ws.target_tracks_for_tool();
        let previews = preview_tag_to_filename_with_rules(
            &targets,
            &app.settings.patterns.tag_to_filename_pattern,
            app.settings.patterns.pad_track_in_pattern,
            &app.settings.io.filename_char_replacements,
        );
        let pat = app.settings.patterns.tag_to_filename_pattern.clone();
        dispatch_rename_jobs(app, previews, Some(pat), true);
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

pub fn show_filename_to_filename(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_rename = false;

    dialog_window(
        ctx,
        "filename_to_filename_v3",
        s.dlg_f2f_title,
        &mut open,
        [740.0, 470.0],
        [560.0, 340.0],
    )
    .show(ctx, |ui| {
            egui::Grid::new("f2f_inputs").num_columns(2).show(ui, |ui| {
                ui.label(s.dlg_f2f_from_lbl);
                format_string_field(
                    ui,
                    "f2f_from_fmt",
                    &mut app.settings.patterns.f2f_from_pattern,
                    380.0,
                    &app.settings.history.pattern_history,
                    &mut app.settings.presets.favorite_patterns,
                );
                ui.end_row();
                ui.label(s.dlg_f2f_to_lbl);
                format_string_field(
                    ui,
                    "f2f_to_fmt",
                    &mut app.settings.patterns.f2f_to_pattern,
                    380.0,
                    &app.settings.history.pattern_history,
                    &mut app.settings.presets.favorite_patterns,
                );
                ui.end_row();
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Positional (%1..%9):");
                for n in 1..=5 {
                    let tok = format!("%{n}");
                    if ui.small_button(&tok).clicked() {
                        app.settings.patterns.f2f_to_pattern.push_str(&tok);
                    }
                }
                if ui.small_button("Preset: %1 - %2 - %3 -> %2 - %1 - %3").clicked() {
                    app.settings.patterns.f2f_from_pattern = "%1 - %2 - %3".to_string();
                    app.settings.patterns.f2f_to_pattern = "%2 - %1 - %3".to_string();
                }
                if ui.small_button("Preset: %1 - %2 -> %2 - %1").clicked() {
                    app.settings.patterns.f2f_from_pattern = "%1 - %2".to_string();
                    app.settings.patterns.f2f_to_pattern = "%2 - %1".to_string();
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut app.settings.io.prune_empty_dirs_on_move,
                    s.dlg_t2f_prune_dirs,
                );
                ui.checkbox(
                    &mut app.settings.io.move_companion_files_on_rename,
                    "Move companion files (.jpg, .cue, .log, ...)",
                );
            });
            ui.separator();

            let cache_key = (
                app.ui_rev,
                app.settings.patterns.f2f_from_pattern.clone(),
                app.settings.patterns.f2f_to_pattern.clone(),
                app.settings.io.filename_char_replacements.clone(),
            );
            let preview_res = {
                let ws = &app.ws;
                let from_pat = &app.settings.patterns.f2f_from_pattern;
                let to_pat = &app.settings.patterns.f2f_to_pattern;
                let rules = &app.settings.io.filename_char_replacements;
                app.dialogs.patterns.f2f_preview.get_or_compute(cache_key, || {
                    let targets = ws.target_tracks_for_tool();
                    preview_filename_to_filename_with_rules(&targets, from_pat, to_pat, rules)
                })
            };
            match preview_res {
                Ok(previews) => {
                    let changed_count = previews
                        .iter()
                        .filter(|p| p.changed && p.error.is_none())
                        .count();
                    let error_count = previews.iter().filter(|p| p.error.is_some()).count();

                    ui.label(format!(
                        "Live preview ({} files, {} to rename, {} errors):",
                        previews.len(),
                        changed_count,
                        error_count
                    ));

                    dialog_bottom_panel(ui, "f2f_footer_panel", |ui| {
                        dialog_footer(ui, |ui| {
                            if ui.button(s.btn_close).clicked() {
                                app.dialogs.active = ActiveDialog::None;
                            }
                            if ui
                                .add_enabled(
                                    changed_count > 0
                                        && error_count == 0
                                        && !app.worker_status.renaming,
                                    egui::Button::new(format!(
                                        "{} ({changed_count})",
                                        s.dlg_t2f_rename_btn
                                    )),
                                )
                                .clicked()
                            {
                                should_rename = true;
                            }
                        });
                    });

                    render_rename_preview_grid(ui, s, "f2f_preview_grid", previews);
                }
                Err(err) => {
                    dialog_bottom_panel(ui, "f2f_err_footer_panel", |ui| {
                        dialog_footer(ui, |ui| {
                            if ui.button(s.btn_close).clicked() {
                                app.dialogs.active = ActiveDialog::None;
                            }
                        });
                    });
                    ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger));
                }
            }
        });

    if should_rename {
        let targets = app.ws.target_tracks_for_tool();
        match preview_filename_to_filename_with_rules(
            &targets,
            &app.settings.patterns.f2f_from_pattern,
            &app.settings.patterns.f2f_to_pattern,
            &app.settings.io.filename_char_replacements,
        ) {
            Ok(previews) => {
                let to_pat = app.settings.patterns.f2f_to_pattern.clone();
                dispatch_rename_jobs(app, previews, Some(to_pat), false);
                app.dialogs.active = ActiveDialog::None;
            }
            Err(e) => {
                tracing::warn!(error = %e, "Filename-to-Filename pattern error");
                app.status_message = format!("Pattern error: {e}");
            }
        }
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

