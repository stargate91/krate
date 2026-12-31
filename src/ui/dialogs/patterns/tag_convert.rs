use eframe::egui;

use crate::core::model::FieldKey;
use crate::core::pattern::{preview_filename_to_tag_any, preview_text_file_to_tag};
use crate::ui::dialogs::{PatternHelperKind, format_pattern_field_with_kind};
use crate::ui::{ActiveDialog, KrateApp};

use super::{
    ExtractedTrackUpdates, apply_extracted_tag_updates, render_extracted_tag_preview_grid,
    render_pattern_footer_docked, show_pattern_dialog_window,
};

pub fn show_filename_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    app.dialogs.patterns.sync_active("filename_to_tag");
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;
    let mut close_clicked = false;
    let compact_w = 480.0;

    let cache_key = (app.ui_rev, app.settings.patterns.filename_to_tag_pattern.clone());
    let preview_res = {
        let ws = &app.ws;
        let pat = &app.settings.patterns.filename_to_tag_pattern;
        app.dialogs
            .patterns
            .f2t_preview
            .get_or_compute(cache_key, || {
                let targets = ws.target_tracks_for_tool();
                preview_filename_to_tag_any(&targets, pat)
            })
            .clone()
    };

    let matched_count = preview_res
        .as_ref()
        .map(|list| list.iter().filter(|p| p.matched).count())
        .unwrap_or(0);
    let can_apply = matched_count > 0;
    let expanded_now = app.dialogs.patterns.preview_expanded;
    let first_filename = preview_res
        .as_ref()
        .ok()
        .and_then(|l| l.first())
        .map(|r| r.file_name.clone())
        .unwrap_or_default();

    show_pattern_dialog_window(
        ctx,
        "filename_to_tag_v4",
        s.dlg_f2t_title,
        &mut open,
        expanded_now,
        compact_w,
        [700.0, 440.0],
        |ui| {
            ui.horizontal(|ui| {
                ui.label("Format string:");
                if !first_filename.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&first_filename)
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        )
                        .truncate(),
                    );
                }
            });
            let edit_w = ui.available_width();
            let resp = format_pattern_field_with_kind(
                ui,
                "f2t_fmt",
                &mut app.settings.patterns.filename_to_tag_pattern,
                edit_w,
                &app.settings.history.pattern_history,
                &mut app.settings.presets.favorite_patterns,
                PatternHelperKind::ExtractTagFields,
            );
            if resp.lost_focus()
                && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter))
                && can_apply
            {
                should_apply = true;
            }

            ui.add_space(4.0);
            match &preview_res {
                Ok(previews) => {
                    if let Some(first) = previews.first() {
                        if first.matched {
                            egui::Grid::new("f2t_compact_first")
                                .num_columns(2)
                                .spacing([12.0, 2.0])
                                .show(ui, |ui| {
                                    for (k, _, new_v) in &first.updates {
                                        let lbl = FieldKey::from_name(k)
                                            .map(|fk| s.field_label(fk).to_string())
                                            .unwrap_or_else(|| k.clone());
                                        ui.label(
                                            egui::RichText::new(lbl)
                                                .small()
                                                .color(ui.visuals().weak_text_color()),
                                        );
                                        ui.label(egui::RichText::new(new_v).small());
                                        ui.end_row();
                                    }
                                });
                        } else {
                            ui.label(
                                egui::RichText::new(s.dlg_f2t_no_match)
                                    .small()
                                    .color(ui.visuals().weak_text_color()),
                            );
                        }
                    }
                }
                Err(err) => {
                    ui.label(
                        egui::RichText::new(err)
                            .small()
                            .color(rack_ui::theme_tokens(ctx).danger),
                    );
                }
            }

            let ok_lbl = if matched_count > 1 {
                format!("{} ({matched_count})", s.btn_ok)
            } else {
                s.btn_ok.to_string()
            };
            let footer = render_pattern_footer_docked(
                ui,
                "f2t_footer_panel",
                s,
                &mut app.dialogs.patterns.preview_expanded,
                can_apply,
                &ok_lbl,
            );
            should_apply |= footer.ok_clicked;
            close_clicked |= footer.cancel_clicked;

            if expanded_now && let Ok(previews) = &preview_res {
                ui.add_space(4.0);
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
        },
    );

    if should_apply && let Ok(previews) = preview_res {
        let pat = app.settings.patterns.filename_to_tag_pattern.clone();
        app.settings.record_pattern_history(&pat);
        let rows: Vec<ExtractedTrackUpdates> = previews
            .into_iter()
            .filter(|p| p.matched)
            .map(|p| (p.track_id, p.updates))
            .collect();
        apply_extracted_tag_updates(app, rows, s.hist_f2t, "Updated tags from filename on");
        app.dialogs.patterns.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    } else if !open || close_clicked {
        app.dialogs.patterns.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    }
}

pub fn show_text_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    app.dialogs.patterns.sync_active("text_to_tag");
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;
    let mut close_clicked = false;
    let compact_w = 500.0;

    let cache_key = (
        app.ui_rev,
        app.dialogs.patterns.text_to_tag_content.clone(),
        app.settings.patterns.text_to_tag_pattern.clone(),
    );
    let preview_res = {
        let ws = &app.ws;
        let content = &app.dialogs.patterns.text_to_tag_content;
        let pat = &app.settings.patterns.text_to_tag_pattern;
        app.dialogs
            .patterns
            .text2tag_preview
            .get_or_compute(cache_key, || {
                let targets = ws.target_tracks_for_tool();
                preview_text_file_to_tag(&targets, content, pat)
            })
            .clone()
    };

    let matched_count = preview_res
        .as_ref()
        .map(|list| list.iter().filter(|p| p.matched).count())
        .unwrap_or(0);
    let can_apply = matched_count > 0;
    let expanded_now = app.dialogs.patterns.preview_expanded;
    let mut load_file_clicked = false;

    show_pattern_dialog_window(
        ctx,
        "text_to_tag_v4",
        s.dlg_text2tag_title,
        &mut open,
        expanded_now,
        compact_w,
        [720.0, 480.0],
        |ui| {
            ui.label("Source:");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("text2tag_source_combo")
                    .width(ui.available_width() - if app.dialogs.patterns.text_source_is_file { 90.0 } else { 0.0 })
                    .selected_text(if app.dialogs.patterns.text_source_is_file {
                        "Text file"
                    } else {
                        "Text"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut app.dialogs.patterns.text_source_is_file,
                            false,
                            "Text",
                        );
                        if ui
                            .selectable_value(
                                &mut app.dialogs.patterns.text_source_is_file,
                                true,
                                "Text file...",
                            )
                            .clicked()
                        {
                            load_file_clicked = true;
                        }
                    });
                if app.dialogs.patterns.text_source_is_file && ui.button("Browse...").clicked() {
                    load_file_clicked = true;
                }
            });

            ui.add_space(4.0);
            ui.label("Text:");
            ui.add(
                egui::TextEdit::multiline(&mut app.dialogs.patterns.text_to_tag_content)
                    .desired_width(f32::INFINITY)
                    .desired_rows(5)
                    .hint_text(s.dlg_text2tag_paste_hint),
            );

            ui.add_space(4.0);
            ui.label("Format string:");
            let edit_w = ui.available_width();
            let resp = format_pattern_field_with_kind(
                ui,
                "text2tag_fmt",
                &mut app.settings.patterns.text_to_tag_pattern,
                edit_w,
                &app.settings.history.pattern_history,
                &mut app.settings.presets.favorite_patterns,
                PatternHelperKind::ExtractTagFields,
            );
            if resp.lost_focus()
                && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter))
                && can_apply
            {
                should_apply = true;
            }

            if let Err(err) = &preview_res {
                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(err)
                        .small()
                        .color(rack_ui::theme_tokens(ctx).danger),
                );
            } else if let Ok(previews) = &preview_res
                && let Some(first) = previews.first()
                && first.matched
            {
                ui.add_space(2.0);
                let summary: Vec<String> = first
                    .updates
                    .iter()
                    .map(|(k, _, v)| format!("{k}: \"{v}\""))
                    .collect();
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(summary.join("  |  "))
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    )
                    .truncate(),
                );
            }

            let ok_lbl = if matched_count > 1 {
                format!("{} ({matched_count})", s.btn_ok)
            } else {
                s.btn_ok.to_string()
            };
            let footer = render_pattern_footer_docked(
                ui,
                "text2tag_footer_panel",
                s,
                &mut app.dialogs.patterns.preview_expanded,
                can_apply,
                &ok_lbl,
            );
            should_apply |= footer.ok_clicked;
            close_clicked |= footer.cancel_clicked;

            if expanded_now && let Ok(previews) = &preview_res {
                ui.add_space(4.0);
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
        },
    );

    if load_file_clicked {
        app.pick_text_to_tag_file_dialog();
    }

    if should_apply && let Ok(previews) = preview_res {
        let pat = app.settings.patterns.text_to_tag_pattern.clone();
        app.settings.record_pattern_history(&pat);
        let rows: Vec<ExtractedTrackUpdates> = previews
            .into_iter()
            .filter(|p| p.matched)
            .map(|p| (p.track_id, p.updates))
            .collect();
        apply_extracted_tag_updates(app, rows, s.hist_text_to_tag, "Applied text lines to");
        app.dialogs.patterns.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    } else if !open || close_clicked {
        app.dialogs.patterns.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    }
}
