use eframe::egui;

use crate::core::model::FieldKey;
use crate::core::pattern::{preview_tag_to_filename_with_rules, preview_tag_to_tag};
use crate::ui::combo_input::combo_text_input;
use crate::ui::dialogs::{
    PatternHelperKind, common_extended_field_suggestions, dialog_scroll_box,
    format_pattern_field_with_kind,
};
use crate::ui::scrollbar::krate_scroll_vertical;
use crate::ui::{ActiveDialog, KrateApp};

use super::{
    dispatch_rename_jobs, render_pattern_footer_docked, show_pattern_dialog_window,
};

pub fn show_tag_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    app.dialogs.patterns.sync_active("tag_to_tag");
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;
    let mut close_clicked = false;
    let compact_w = 480.0;

    let cache_key = (
        app.ui_rev,
        app.settings.patterns.t2t_target_field.clone(),
        app.settings.patterns.t2t_pattern.clone(),
        app.settings.io.filename_char_replacements.clone(),
    );
    let rows = {
        let ws = &app.ws;
        let tf = &app.settings.patterns.t2t_target_field;
        let pat = &app.settings.patterns.t2t_pattern;
        let rules = &app.settings.io.filename_char_replacements;
        app.dialogs
            .patterns
            .t2t_preview
            .get_or_compute(cache_key, || {
                let targets = ws.target_tracks_for_tool();
                preview_tag_to_tag(&targets, tf, pat, rules)
            })
            .clone()
    };
    let changed_rows = rows.iter().filter(|r| r.changed && r.error.is_none()).count();
    let error_rows = rows.iter().filter(|r| r.error.is_some()).count();
    let can_apply = changed_rows > 0
        && error_rows == 0
        && !app.settings.patterns.t2t_target_field.trim().is_empty();
    let expanded_now = app.dialogs.patterns.preview_expanded;

    show_pattern_dialog_window(
        ctx,
        "tag_to_tag_v4",
        s.dlg_t2t_title,
        &mut open,
        expanded_now,
        compact_w,
        [700.0, 440.0],
        |ui| {
            let edit_w = ui.available_width();
            ui.label("Field:");
            let field_edit_id = ui.make_persistent_id("t2t_field_combo");
            let current_field = app.settings.patterns.t2t_target_field.clone();
            let mut picked_field: Option<String> = None;
            combo_text_input(
                ui,
                field_edit_id,
                &mut app.settings.patterns.t2t_target_field,
                Some(edit_w),
                Some("TITLE, ARTIST, _FILENAME, ..."),
                "Select target field",
                220.0,
                |ui, popup_w| {
                    let row_w = (popup_w - 16.0).max(160.0);
                    krate_scroll_vertical(ui, "t2t_field_combo_scroll", Some(260.0), |ui| {
                        for tok in ["_FILENAME", "_DIRECTORY"] {
                            if ui
                                .add(
                                    egui::Button::selectable(
                                        current_field.eq_ignore_ascii_case(tok),
                                        tok,
                                    )
                                    .min_size(egui::vec2(row_w, 20.0)),
                                )
                                .clicked()
                            {
                                picked_field = Some(tok.to_string());
                                ui.close();
                            }
                        }
                        ui.separator();
                        for fk in FieldKey::ALL {
                            let name = fk.canonical_name();
                            if ui
                                .add(
                                    egui::Button::selectable(
                                        current_field.eq_ignore_ascii_case(name),
                                        name,
                                    )
                                    .min_size(egui::vec2(row_w, 20.0)),
                                )
                                .clicked()
                            {
                                picked_field = Some(name.to_string());
                                ui.close();
                            }
                        }
                        ui.separator();
                        for &ext in common_extended_field_suggestions() {
                            if ui
                                .add(
                                    egui::Button::selectable(
                                        current_field.eq_ignore_ascii_case(ext),
                                        ext,
                                    )
                                    .min_size(egui::vec2(row_w, 20.0)),
                                )
                                .clicked()
                            {
                                picked_field = Some(ext.to_string());
                                ui.close();
                            }
                        }
                    });
                },
            );
            if let Some(pf) = picked_field {
                app.settings.patterns.t2t_target_field = pf;
            }

            ui.add_space(4.0);
            ui.label("Format string:");
            let resp = format_pattern_field_with_kind(
                ui,
                "t2t_fmt",
                &mut app.settings.patterns.t2t_pattern,
                edit_w,
                &app.settings.history.pattern_history,
                &mut app.settings.presets.favorite_patterns,
                PatternHelperKind::FullTagsAndFunctions,
            );
            if resp.lost_focus()
                && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter))
                && can_apply
            {
                should_apply = true;
            }

            ui.add_space(4.0);
            if let Some(first) = rows.first() {
                let tokens = rack_ui::theme_tokens(ctx);
                if let Some(err) = &first.error {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("{} ({err})", first.new_value))
                                .small()
                                .color(tokens.danger),
                        )
                        .truncate(),
                    );
                } else {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&first.new_value)
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        )
                        .truncate(),
                    );
                }
            }

            let ok_lbl = if changed_rows > 1 {
                format!("{} ({changed_rows})", s.btn_ok)
            } else {
                s.btn_ok.to_string()
            };
            let footer = render_pattern_footer_docked(
                ui,
                "t2t_footer_panel",
                s,
                &mut app.dialogs.patterns.preview_expanded,
                can_apply,
                &ok_lbl,
            );
            should_apply |= footer.ok_clicked;
            close_clicked |= footer.cancel_clicked;

            if expanded_now {
                ui.add_space(4.0);
                dialog_scroll_box(ui, "t2t_preview_scroll", |ui| {
                    egui::Grid::new("t2t_preview_grid")
                        .striped(true)
                        .num_columns(3)
                        .show(ui, |ui| {
                            ui.strong(s.col_file);
                            ui.strong(s.col_old);
                            ui.strong(s.col_new);
                            ui.end_row();
                            for row in rows.iter().take(180) {
                                let tokens = rack_ui::theme_tokens(ui.ctx());
                                ui.label(&row.file_name);
                                ui.label(&row.old_value);
                                if let Some(err) = &row.error {
                                    ui.label(
                                        egui::RichText::new(format!("{} ({err})", row.new_value))
                                            .color(tokens.danger),
                                    );
                                } else if row.changed {
                                    ui.label(
                                        egui::RichText::new(&row.new_value).color(tokens.success),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new(&row.new_value)
                                            .color(ui.visuals().weak_text_color()),
                                    );
                                }
                                ui.end_row();
                            }
                        });
                });
            }
        },
    );

    if should_apply {
        let target_field = app
            .settings
            .patterns
            .t2t_target_field
            .trim()
            .to_ascii_uppercase();
        let pattern = app.settings.patterns.t2t_pattern.clone();
        app.settings.record_pattern_history(&pattern);
        if target_field == "_FILENAME" {
            let refs = app.ws.target_tracks_for_tool();
            let previews = preview_tag_to_filename_with_rules(
                &refs,
                &pattern,
                true,
                &app.settings.io.filename_char_replacements,
            );
            dispatch_rename_jobs(app, previews, None, false);
            app.dialogs.patterns.preview_expanded = false;
            app.dialogs.active = ActiveDialog::None;
        } else {
            let action = crate::core::actions::BatchAction::FormatAnyField {
                field_name: target_field,
                template: pattern,
                pad_track: true,
            };
            match app.execute_single_batch_action(&action, s.hist_t2t) {
                Ok(count) => {
                    app.status_message = format!("Tag to Tag: {count} field(s) updated.");
                    app.dialogs.patterns.preview_expanded = false;
                    app.dialogs.active = ActiveDialog::None;
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Tag-to-Tag batch action failed");
                    app.status_message = format!("Tag-to-Tag failed: {e}");
                }
            }
        }
    } else if !open || close_clicked {
        app.dialogs.patterns.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    }
}
