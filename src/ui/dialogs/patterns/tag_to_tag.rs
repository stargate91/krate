use eframe::egui;

use crate::core::model::FieldKey;
use crate::core::pattern::{preview_tag_to_filename_with_rules, preview_tag_to_tag};
use crate::ui::dialogs::{
    common_extended_field_suggestions, dialog_footer, dialog_window, format_string_field,
};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::ui::{ActiveDialog, KrateApp};

use super::dispatch_rename_jobs;

pub fn show_tag_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    dialog_window(
        ctx,
        "tag_to_tag_v2",
        s.dlg_t2t_title,
        &mut open,
        [720.0, 450.0],
        [540.0, 340.0],
    )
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
                                let name = fk.canonical_name();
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

            let cache_key = (
                app.ui_rev,
                app.settings.t2t_target_field.clone(),
                app.settings.t2t_pattern.clone(),
                app.settings.filename_char_replacements.clone(),
            );
            let rows = {
                let ws = &app.ws;
                let tf = &app.settings.t2t_target_field;
                let pat = &app.settings.t2t_pattern;
                let rules = &app.settings.filename_char_replacements;
                app.dialogs.t2t_preview.get_or_compute(cache_key, || {
                    let targets = ws.target_tracks_for_tool();
                    preview_tag_to_tag(&targets, tf, pat, rules)
                })
            };
            let changed_rows = rows.iter().filter(|r| r.changed).count();

            let prev_w = ui.available_width();
            let prev_h = (ui.available_height() - 40.0).max(180.0);
            ui.allocate_ui_with_layout(
                egui::vec2(prev_w, prev_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let iw = ui.available_width();
                        let ih = ui.available_height().max(160.0);
                        ui.set_min_size(egui::vec2(iw, ih));
                        krate_scroll_vertical_fill(ui, "t2t_preview_scroll", ih, |ui| {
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
                                                egui::RichText::new(format!(
                                                    "{} ({err})",
                                                    row.new_value
                                                ))
                                                .color(tokens.danger),
                                            );
                                        } else if row.changed {
                                            ui.label(
                                                egui::RichText::new(&row.new_value)
                                                    .color(tokens.success),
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
                    });
                },
            );

            ui.separator();
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui
                    .add_enabled(
                        changed_rows > 0 && !app.settings.t2t_target_field.trim().is_empty(),
                        egui::Button::new(format!("{} ({changed_rows})", s.btn_apply)),
                    )
                    .clicked()
                {
                    should_apply = true;
                }
            });
        });

    if should_apply {
        let target_field = app.settings.t2t_target_field.trim().to_ascii_uppercase();
        let pattern = app.settings.t2t_pattern.clone();
        app.settings.record_pattern_history(&pattern);
        if target_field == "_FILENAME" {
            let refs = app.ws.target_tracks_for_tool();
            let previews = preview_tag_to_filename_with_rules(
                &refs,
                &pattern,
                true,
                &app.settings.filename_char_replacements,
            );
            dispatch_rename_jobs(app, previews, None, false);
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
                    app.dialogs.active = ActiveDialog::None;
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Tag-to-Tag batch action failed");
                    app.status_message = format!("Tag-to-Tag failed: {e}");
                }
            }
        }
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

