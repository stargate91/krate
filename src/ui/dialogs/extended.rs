use eframe::egui;

use crate::core::io::common_extended_field_suggestions;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, KrateApp};

pub fn show_extended_tags(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    egui::Window::new(format!(
        "{} ({} file(s))",
        s.dlg_ext_title,
        app.dialogs.extended_target_ids.len()
    ))
    .open(&mut open)
    .default_width(680.0)
    .resizable(true)
    .show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut app.dialogs.extended_tab, 0, s.dlg_ext_fields_tab);
            ui.selectable_value(&mut app.dialogs.extended_tab, 1, s.dlg_ext_lyrics_tab);
        });
        ui.separator();

        if app.dialogs.extended_tab == 0 {
            ui.label(
                egui::RichText::new(s.dlg_ext_multi_hint)
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
            ui.add_space(4.0);

            let keys: Vec<String> = app
                .dialogs
                .extended_buffers
                .keys()
                .filter(|k| k.as_str() != "UNSYNCEDLYRICS" && !app.dialogs.extended_removed.contains(*k))
                .cloned()
                .collect();

            let mut to_remove: Option<String> = None;

            egui::ScrollArea::vertical()
                .id_salt("extended_fields_scroll")
                .max_height(300.0)
                .show(ui, |ui| {
                    egui::Grid::new("extended_fields_grid")
                        .striped(true)
                        .num_columns(3)
                        .show(ui, |ui| {
                            ui.strong(s.dlg_ext_field_name);
                            ui.strong(s.dlg_ext_field_value);
                            ui.label("");
                            ui.end_row();

                            for key in &keys {
                                let is_keep =
                                    app.dialogs.extended_keep.get(key).copied().unwrap_or(false);
                                ui.label(egui::RichText::new(key).monospace().strong());
                                if let Some(buf) = app.dialogs.extended_buffers.get_mut(key) {
                                    let mut te =
                                        egui::TextEdit::singleline(buf).desired_width(360.0);
                                    if is_keep {
                                        te = te.hint_text("<keep>");
                                    }
                                    if ui.add(te).changed() {
                                        app.dialogs.extended_keep.insert(key.clone(), false);
                                    }
                                }
                                if small_icon_button(ui, IconKind::Clear, true)
                                    .on_hover_text(s.dlg_ext_remove_field)
                                    .clicked()
                                {
                                    to_remove = Some(key.clone());
                                }
                                ui.end_row();
                            }
                        });
                });

            if let Some(rm_key) = to_remove {
                app.dialogs.extended_removed.insert(rm_key.clone());
                app.dialogs.extended_buffers.insert(rm_key.clone(), String::new());
                app.dialogs.extended_keep.insert(rm_key, false);
            }

            ui.separator();
            ui.strong(s.dlg_ext_add_field);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("ext_field_preset")
                    .width(150.0)
                    .selected_text(if app.dialogs.extended_new_field.is_empty() {
                        s.dlg_ext_field_name
                    } else {
                        app.dialogs.extended_new_field.as_str()
                    })
                    .show_ui(ui, |ui| {
                        for &name in common_extended_field_suggestions() {
                            if ui.selectable_label(false, name).clicked() {
                                app.dialogs.extended_new_field = name.to_string();
                            }
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.extended_new_field)
                        .desired_width(130.0)
                        .hint_text("FIELD_NAME"),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.extended_new_value)
                        .desired_width(220.0)
                        .hint_text(s.dlg_ext_field_value),
                );
                let normalized = app.dialogs.extended_new_field.trim().to_ascii_uppercase();
                if ui
                    .add_enabled(!normalized.is_empty(), egui::Button::new(s.dlg_ext_btn_add))
                    .clicked()
                {
                    app.dialogs.extended_removed.remove(&normalized);
                    app.dialogs
                        .extended_buffers
                        .insert(normalized.clone(), app.dialogs.extended_new_value.clone());
                    app.dialogs.extended_keep.insert(normalized, false);
                    app.dialogs.extended_new_field.clear();
                    app.dialogs.extended_new_value.clear();
                }
            });
        } else {
            let mut te = egui::TextEdit::multiline(&mut app.dialogs.extended_lyrics)
                .desired_width(f32::INFINITY)
                .desired_rows(14);
            if app.dialogs.extended_lyrics_keep {
                te = te.hint_text("<keep> (lyrics differ across selected tracks)");
            }
            if ui.add(te).changed() {
                app.dialogs.extended_lyrics_keep = false;
            }
        }

        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(s.btn_apply).clicked() {
                should_apply = true;
            }
            if ui.button(s.btn_close).clicked() {
                app.dialogs.active = ActiveDialog::None;
            }
        });
    });

    if should_apply {
        let ids = app.dialogs.extended_target_ids.clone();
        let before = app.capture_snapshots(&ids);
        let removed = app.dialogs.extended_removed.clone();
        let buffers = app.dialogs.extended_buffers.clone();
        let keep = app.dialogs.extended_keep.clone();
        let lyrics = app.dialogs.extended_lyrics.clone();
        let lyrics_keep = app.dialogs.extended_lyrics_keep;

        for &id in &ids {
            if let Some(&idx) = app.track_index_by_id.get(&id) {
                let tags = &mut app.tracks[idx].current_tags;
                for rm in &removed {
                    tags.set_any(rm, String::new());
                }
                for (k, val) in &buffers {
                    if removed.contains(k) || k == "UNSYNCEDLYRICS" {
                        continue;
                    }
                    if !keep.get(k).copied().unwrap_or(false) {
                        tags.set_any(k, val.clone());
                    }
                }
                if !lyrics_keep {
                    tags.set_any("UNSYNCEDLYRICS", lyrics.clone());
                }
            }
        }

        app.push_tag_history(s.hist_extended_tags, before, None);
        app.editor_sync_needed = true;
        app.view_dirty = true;
        app.sort_needed = true;
        app.status_message = format!("Updated extended tags on {} track(s).", ids.len());
        app.maybe_auto_save();
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

