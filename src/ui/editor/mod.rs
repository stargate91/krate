mod cover_section;
mod state;

use eframe::egui;

use crate::core::settings::{FieldSize, TagInputKind};
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, draw_inline_icon, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical;

use cover_section::render_cover_section;
use state::{
    apply_field_to_selection, collect_field_history_values, collect_genre_options,
    field_display_label, is_field_dirty_in_selection, revert_field_in_selection,
    sync_editor_buffers,
};

pub fn show_editor_panel(app: &mut KrateApp, ui: &mut egui::Ui) {
    if !app.settings.show_tag_panel {
        return;
    }
    if app.editor_sync_needed {
        sync_editor_buffers(app);
    }

    let selected_count = app.ws.selected_ids.len();
    let s = app.strings();

    let panel_resp = egui::Panel::left("left_tag_editor")
        .resizable(true)
        .default_size(app.settings.editor_panel_width)
        .min_size(240.0)
        .max_size(480.0)
        .show(ui, |ui| {
            krate_scroll_vertical(ui, "editor_panel_scroll", None, |ui| {
                ui.add_space(4.0);
                // Directory switcher + Subdirectories toggle
                ui.horizontal(|ui| {
                    let dir_display = app
                        .settings
                        .last_folder
                        .as_deref()
                        .map(|p| {
                            std::path::Path::new(p)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(p)
                        })
                        .unwrap_or("(No folder)");
                    ui.label(
                        egui::RichText::new(format!("Dir: {dir_display}"))
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    )
                    .on_hover_text(app.settings.last_folder.as_deref().unwrap_or(""));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("...").on_hover_text("Change Directory").clicked() {
                            app.open_folder_dialog(false);
                        }
                        if ui
                            .checkbox(&mut app.settings.scan_subdirectories, "Subdirs")
                            .on_hover_text("Include subdirectories when scanning")
                            .changed()
                            && !app.last_scan_paths.is_empty()
                        {
                            app.refresh_workspace();
                        }
                    });
                });
                ui.separator();
                if selected_count == 0 {
                    ui.heading(s.editor_title);
                    ui.separator();
                    ui.label(s.editor_empty);
                    return;
                }

                if selected_count == 1 {
                    ui.heading(s.editor_single);
                    if let Some(&id) = app.ws.selected_ids.iter().next()
                        && let Some(t) = app.ws.track_by_id(id)
                    {
                        ui.label(
                            egui::RichText::new(&t.file_name)
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        );
                    }
                } else {
                    ui.heading(format!(
                        "{} ({selected_count} {})",
                        s.editor_title, s.editor_files_word
                    ));
                    ui.label(
                        egui::RichText::new(s.editor_keep_hint)
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    );
                }

                ui.separator();

                let mut any_field_changed = false;
                let dirty_color = egui::Color32::from_rgb(235, 165, 50);

                let visible_indices: Vec<usize> = app
                    .settings
                    .tag_panel_fields
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.visible && !f.field_name.trim().is_empty())
                    .map(|(idx, _)| idx)
                    .collect();

                let mut i = 0;
                while i < visible_indices.len() {
                    let idx_a = visible_indices[i];
                    let is_half_pair = app.settings.tag_panel_fields[idx_a].size == FieldSize::Half
                        && i + 1 < visible_indices.len()
                        && app.settings.tag_panel_fields[visible_indices[i + 1]].size
                            == FieldSize::Half;
                    if is_half_pair {
                        let idx_b = visible_indices[i + 1];
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width((ui.available_width() - 8.0) * 0.5);
                                if render_panel_field(app, ui, idx_a, dirty_color) {
                                    any_field_changed = true;
                                }
                            });
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                if render_panel_field(app, ui, idx_b, dirty_color) {
                                    any_field_changed = true;
                                }
                            });
                        });
                        i += 2;
                    } else {
                        if render_panel_field(app, ui, idx_a, dirty_color) {
                            any_field_changed = true;
                        }
                        i += 1;
                    }
                }

                if any_field_changed {
                    app.ws.view_dirty = true;
                    app.ws.sort_needed = true;
                }

                ui.add_space(6.0);
                let extra_dirty = app.editor_extra_dirty;
                ui.horizontal(|ui| {
                    if ui.button(s.editor_extended_btn).clicked() {
                        app.open_extended_tags_dialog();
                    }
                    if extra_dirty {
                        draw_inline_icon(ui, IconKind::DirtyDot, 10.0, dirty_color)
                            .on_hover_text(s.editor_modified_field);
                    }
                });

                ui.add_space(8.0);
                ui.separator();
                ui.strong(s.editor_cover_title);
                ui.add_space(4.0);

                render_cover_section(app, ui, dirty_color);
            });
        });

    app.settings.editor_panel_width = panel_resp.response.rect.width();
}

fn render_panel_field(
    app: &mut KrateApp,
    ui: &mut egui::Ui,
    field_idx: usize,
    dirty_color: egui::Color32,
) -> bool {
    let s = app.strings();
    let kind = app.settings.tag_panel_fields[field_idx].kind;
    let desired_rows = app.settings.tag_panel_fields[field_idx].desired_rows;
    if kind == TagInputKind::Heading {
        ui.add_space(4.0);
        ui.strong(&app.settings.tag_panel_fields[field_idx].label);
        ui.separator();
        return false;
    }

    if kind == TagInputKind::ReadOnlyInfo {
        let def = &app.settings.tag_panel_fields[field_idx];
        let expr = if !def.default_value.trim().is_empty() {
            def.default_value.as_str()
        } else {
            def.field_name.as_str()
        };
        let mut display = String::new();
        let mut mixed = false;
        for (i, id) in app.ws.selected_ids.iter().enumerate() {
            if let Some(tr) = app.ws.track_by_id(*id) {
                let val = crate::core::pattern::format_track_template(
                    tr,
                    i + 1,
                    app.ws.selected_ids.len(),
                    expr,
                    false,
                );
                if i == 0 {
                    display = val;
                } else if val != display {
                    mixed = true;
                    break;
                }
            }
        }
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&def.label).small());
            ui.label(
                egui::RichText::new(if mixed { "<keep>" } else { display.as_str() })
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
        });
        return false;
    }

    let key = app.settings.tag_panel_fields[field_idx]
        .field_name
        .trim()
        .to_ascii_uppercase();
    let label = field_display_label(app, &app.settings.tag_panel_fields[field_idx]);
    let dirty = is_field_dirty_in_selection(app, &key);
    let is_keep = app.editor_keep.get(&key).copied().unwrap_or(false);

    if kind == TagInputKind::Checkbox {
        let cur_val = app.editor_buffers.get(&key).map(String::as_str).unwrap_or("");
        let mut checked = !is_keep && matches!(cur_val.trim(), "1" | "true" | "TRUE" | "yes" | "YES");
        let mut changed = false;
        ui.horizontal(|ui| {
            if dirty {
                draw_inline_icon(ui, IconKind::DirtyDot, 10.0, dirty_color)
                    .on_hover_text(s.editor_modified_field);
            }
            let chk_label = if is_keep {
                format!("{label} (<keep>)")
            } else {
                label.clone()
            };
            if ui.checkbox(&mut checked, chk_label).changed() {
                let new_val = if checked { "1" } else { "" };
                app.editor_buffers.insert(key.clone(), new_val.to_string());
                app.editor_keep.insert(key.clone(), false);
                apply_field_to_selection(app, &key, &label, new_val, false);
                changed = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if dirty
                    && small_icon_button(ui, IconKind::Revert, true)
                        .on_hover_text(s.editor_revert_field)
                        .clicked()
                {
                    revert_field_in_selection(app, &key, &label);
                }
            });
        });
        return changed;
    }

    let mut genre_picked: Option<String> = None;
    let mut history_picked: Option<String> = None;
    let mut revert_to_keep = false;
    ui.horizontal(|ui| {
        if dirty {
            draw_inline_icon(ui, IconKind::DirtyDot, 10.0, dirty_color)
                .on_hover_text(s.editor_modified_field);
        }
        ui.label(egui::RichText::new(&label).small());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if dirty
                && small_icon_button(ui, IconKind::Revert, true)
                    .on_hover_text(s.editor_revert_field)
                    .clicked()
            {
                revert_field_in_selection(app, &key, &label);
            }
            if kind == TagInputKind::GenreCombo {
                egui::ComboBox::from_id_salt(("genre_presets_combo", &key))
                    .width(18.0)
                    .selected_text("")
                    .show_ui(ui, |ui| {
                        let genres = collect_genre_options(app);
                        for g in &genres {
                            if ui.selectable_label(false, g).clicked() {
                                genre_picked = Some(g.clone());
                            }
                        }
                    });
            } else {
                if kind == TagInputKind::Text
                    && (!app.ws.tracks.is_empty() || app.ws.selected_ids.len() > 1)
                {
                    ui.menu_button("▾", |ui| {
                        ui.set_min_width(180.0);
                        if app.ws.selected_ids.len() > 1 && ui.button("<keep>").clicked() {
                            revert_to_keep = true;
                            ui.close();
                        }
                        if ui.button("<blank>").clicked() {
                            history_picked = Some(String::new());
                            ui.close();
                        }
                        let hist_vals = collect_field_history_values(app, &key);
                        if !hist_vals.is_empty() {
                            ui.separator();
                            krate_scroll_vertical(
                                ui,
                                ("editor_field_hist", key.as_str()),
                                Some(200.0),
                                |ui| {
                                    for hv in hist_vals {
                                        if ui.button(&hv).clicked() {
                                            history_picked = Some(hv);
                                            ui.close();
                                        }
                                    }
                                },
                            );
                        }
                    })
                    .response
                    .on_hover_text("Pick <keep>, <blank>, or existing value");
                }
                if app.ws.selected_ids.len() > 1
                    && !is_keep
                    && small_icon_button(ui, IconKind::Clear, true)
                        .on_hover_text(s.editor_clear_field)
                        .clicked()
                {
                    app.editor_buffers.insert(key.clone(), String::new());
                    app.editor_keep.insert(key.clone(), false);
                    apply_field_to_selection(app, &key, &label, "", false);
                    app.ws.view_dirty = true;
                }
            }
        });
    });

    if revert_to_keep {
        revert_field_in_selection(app, &key, &label);
        return false;
    }

    if let Some(g) = genre_picked.or(history_picked) {
        app.editor_buffers.insert(key.clone(), g.clone());
        app.editor_keep.insert(key.clone(), false);
        apply_field_to_selection(app, &key, &label, &g, false);
        return true;
    }

    let buf = app.editor_buffers.entry(key.clone()).or_default();
    let mut edit = if kind == TagInputKind::Multiline {
        egui::TextEdit::multiline(buf)
            .desired_rows(desired_rows.max(1) as usize)
            .desired_width(f32::INFINITY)
    } else {
        egui::TextEdit::singleline(buf).desired_width(f32::INFINITY)
    };
    if is_keep {
        edit = edit.hint_text("<keep>");
    }
    let resp = ui.add(edit);
    if resp.changed() {
        app.editor_keep.insert(key.clone(), false);
        let val = buf.clone();
        apply_field_to_selection(app, &key, &label, &val, true);
        return true;
    }
    false
}

