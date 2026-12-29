use eframe::egui;

use crate::core::pattern::{preview_filename_to_tag_any, preview_text_file_to_tag};
use crate::core::text_util::decode_text_bytes_lossy;
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer, dialog_window, format_string_field};
use crate::ui::{ActiveDialog, KrateApp};

use super::{
    ExtractedTrackUpdates, apply_extracted_tag_updates, render_extracted_tag_preview_grid,
};

pub fn show_filename_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    dialog_window(
        ctx,
        "filename_to_tag_v3",
        s.dlg_f2t_title,
        &mut open,
        [720.0, 450.0],
        [540.0, 340.0],
    )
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
            let cache_key = (app.ui_rev, app.settings.filename_to_tag_pattern.clone());
            let preview_res = {
                let ws = &app.ws;
                let pat = &app.settings.filename_to_tag_pattern;
                app.dialogs.f2t_preview.get_or_compute(cache_key, || {
                    let targets = ws.target_tracks_for_tool();
                    preview_filename_to_tag_any(&targets, pat)
                })
            };
            match preview_res {
                Ok(previews) => {
                    let matched_count = previews.iter().filter(|p| p.matched).count();
                    ui.label(format!(
                        "Live preview ({matched_count}/{} files matched):",
                        previews.len()
                    ));

                    dialog_bottom_panel(ui, "f2t_footer_panel", |ui| {
                        dialog_footer(ui, |ui| {
                            if ui.button(s.btn_close).clicked() {
                                app.dialogs.active = ActiveDialog::None;
                            }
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
                        });
                    });

                    render_extracted_tag_preview_grid(
                        ui,
                        s,
                        "f2t_preview_grid",
                        200,
                        previews
                            .iter()
                            .map(|r| (r.file_name.as_str(), r.matched, r.updates.as_slice())),
                        true,
                    );
                }
                Err(err) => {
                    dialog_bottom_panel(ui, "f2t_err_footer_panel", |ui| {
                        dialog_footer(ui, |ui| {
                            if ui.button(s.btn_close).clicked() {
                                app.dialogs.active = ActiveDialog::None;
                            }
                        });
                    });
                    ui.label(
                        egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger),
                    );
                }
            }
        });

    if should_apply {
        let pat = app.settings.filename_to_tag_pattern.clone();
        app.settings.record_pattern_history(&pat);
        let targets = app.ws.target_tracks_for_tool();
        match preview_filename_to_tag_any(&targets, &app.settings.filename_to_tag_pattern) {
            Ok(previews) => {
                let rows: Vec<ExtractedTrackUpdates> = previews
                    .into_iter()
                    .filter(|p| p.matched)
                    .map(|p| (p.track_id, p.updates))
                    .collect();
                apply_extracted_tag_updates(app, rows, s.hist_f2t, "Updated tags from filename on");
                app.dialogs.active = ActiveDialog::None;
            }
            Err(e) => {
                tracing::warn!(error = %e, "Filename-to-Tag pattern error");
                app.status_message = format!("Pattern error: {e}");
            }
        }
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

pub fn show_text_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    dialog_window(
        ctx,
        "text_to_tag_v3",
        s.dlg_text2tag_title,
        &mut open,
        [740.0, 490.0],
        [560.0, 360.0],
    )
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
                            tracing::warn!(path = %path.display(), error = %e, "Failed reading Text-to-Tag file");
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

            let cache_key = (
                app.ui_rev,
                app.dialogs.text_to_tag_content.clone(),
                app.settings.text_to_tag_pattern.clone(),
            );
            let preview_res = {
                let ws = &app.ws;
                let content = &app.dialogs.text_to_tag_content;
                let pat = &app.settings.text_to_tag_pattern;
                app.dialogs.text2tag_preview.get_or_compute(cache_key, || {
                    let targets = ws.target_tracks_for_tool();
                    preview_text_file_to_tag(&targets, content, pat)
                })
            };
            match preview_res {
                Ok(previews) => {
                    let matched_count = previews.iter().filter(|p| p.matched).count();
                    ui.label(format!("Matched {matched_count}/{} lines:", previews.len()));

                    dialog_bottom_panel(ui, "text2tag_footer_panel", |ui| {
                        dialog_footer(ui, |ui| {
                            if ui.button(s.btn_close).clicked() {
                                app.dialogs.active = ActiveDialog::None;
                            }
                            if ui
                                .add_enabled(
                                    matched_count > 0,
                                    egui::Button::new(format!("{} ({matched_count})", s.dlg_f2t_apply_btn)),
                                )
                                .clicked()
                            {
                                should_apply = true;
                            }
                        });
                    });

                    render_extracted_tag_preview_grid(
                        ui,
                        s,
                        "text2tag_preview_grid",
                        150,
                        previews
                            .iter()
                            .map(|r| (r.file_name.as_str(), r.matched, r.updates.as_slice())),
                        false,
                    );
                }
                Err(err) => {
                    dialog_bottom_panel(ui, "text2tag_err_footer_panel", |ui| {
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

    if should_apply {
        let pat = app.settings.text_to_tag_pattern.clone();
        app.settings.record_pattern_history(&pat);
        let targets = app.ws.target_tracks_for_tool();
        match preview_text_file_to_tag(
            &targets,
            &app.dialogs.text_to_tag_content,
            &app.settings.text_to_tag_pattern,
        ) {
            Ok(previews) => {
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
                app.dialogs.active = ActiveDialog::None;
            }
            Err(e) => {
                tracing::warn!(error = %e, "Text-to-Tag pattern error");
                app.status_message = format!("Pattern error: {e}");
            }
        }
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
