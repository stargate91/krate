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
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add_space(2.0);
                if selected_count == 0 {
                    ui.label(
                        egui::RichText::new(s.editor_empty)
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    );
                } else if selected_count == 1 {
                    ui.horizontal(|ui| {
                        ui.strong(s.editor_single);
                        if let Some(&id) = app.ws.selected_ids.iter().next()
                            && let Some(t) = app.ws.track_by_id(id)
                        {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&t.file_name)
                                        .small()
                                        .color(ui.visuals().weak_text_color()),
                                )
                                .truncate(),
                            );
                        }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.strong(format!(
                            "{} ({selected_count} {})",
                            s.editor_title, s.editor_files_word
                        ));
                    });
                    ui.label(
                        egui::RichText::new(s.editor_keep_hint)
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    );
                }

                ui.add_space(2.0);

                let mut any_field_changed = false;
                let dirty_color = rack_ui::theme_tokens(ui.ctx()).warn;

                let visible_indices: Vec<usize> = app
                    .settings
                    .tag_panel_fields
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.visible && !f.field_name.trim().is_empty())
                    .map(|(idx, _)| idx)
                    .collect();

                ui.add_enabled_ui(selected_count > 0, |ui| {
                    let mut i = 0;
                    while i < visible_indices.len() {
                        let row_start = i;
                        let mut row_weight_sum = 0.0f32;
                        while i < visible_indices.len() {
                            let sz = app.settings.tag_panel_fields[visible_indices[i]].size;
                            if sz == FieldSize::Full {
                                if i == row_start {
                                    i += 1;
                                }
                                break;
                            }
                            let w = sz.row_weight();
                            if i > row_start && row_weight_sum + w > 1.02 {
                                break;
                            }
                            row_weight_sum += w;
                            i += 1;
                        }

                        let row_len = i - row_start;
                        if row_len == 1 {
                            let idx = visible_indices[row_start];
                            let sz = app.settings.tag_panel_fields[idx].size;
                            if sz == FieldSize::Full {
                                if render_panel_field(app, ui, idx, dirty_color) {
                                    any_field_changed = true;
                                }
                            } else {
                                let w = (ui.available_width() * sz.row_weight()).clamp(84.0, ui.available_width());
                                ui.vertical(|ui| {
                                    ui.set_min_width(w);
                                    ui.set_max_width(w);
                                    if render_panel_field(app, ui, idx, dirty_color) {
                                        any_field_changed = true;
                                    }
                                });
                            }
                        } else {
                            let total_w = ui.available_width();
                            let spacing = ui.spacing().item_spacing.x;
                            let usable_w =
                                (total_w - spacing * ((row_len - 1) as f32)).max(90.0);
                            let norm = if row_weight_sum > 0.0 {
                                row_weight_sum
                            } else {
                                1.0
                            };
                            ui.horizontal(|ui| {
                                for pos in row_start..i {
                                    let idx = visible_indices[pos];
                                    let w = (usable_w
                                        * (app.settings.tag_panel_fields[idx].size.row_weight()
                                            / norm))
                                        .max(40.0);
                                    ui.vertical(|ui| {
                                        ui.set_min_width(w);
                                        ui.set_max_width(w);
                                        if render_panel_field(app, ui, idx, dirty_color) {
                                            any_field_changed = true;
                                        }
                                    });
                                }
                            });
                        }
                    }
                });

                if any_field_changed {
                    app.ws.view_dirty = true;
                    app.ws.sort_needed = true;
                }

                ui.add_space(4.0);
                // Directory switcher (Mp3tag-style position above Cover Art)
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Directory").small());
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
                let mut picked_recent: Option<std::path::PathBuf> = None;
                let dir_full = app
                    .settings
                    .last_folder
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        app.last_scan_paths.first().map(|p| {
                            if p.is_dir() {
                                p.display().to_string()
                            } else {
                                p.parent()
                                    .map(|par| par.display().to_string())
                                    .unwrap_or_default()
                            }
                        })
                    })
                    .or_else(|| {
                        app.ws
                            .tracks
                            .first()
                            .and_then(|t| t.path.parent())
                            .map(|p| p.display().to_string())
                    })
                    .unwrap_or_default();
                let dir_label = if dir_full.is_empty() {
                    "(No folder)".to_string()
                } else {
                    dir_full.clone()
                };
                egui::ComboBox::from_id_salt("tag_panel_dir_combo")
                    .width(ui.available_width())
                    .wrap_mode(egui::TextWrapMode::Truncate)
                    .selected_text(dir_label)
                    .show_ui(ui, |ui| {
                        if ui.button("Browse Folder...").clicked() {
                            app.open_folder_dialog(false);
                            ui.close();
                        }
                        if !app.settings.recent_folders.is_empty() {
                            ui.separator();
                            for rec in &app.settings.recent_folders {
                                let selected = rec.eq_ignore_ascii_case(&dir_full);
                                if ui.selectable_label(selected, rec).clicked() {
                                    picked_recent = Some(std::path::PathBuf::from(rec));
                                    ui.close();
                                }
                            }
                        }
                    })
                    .response
                    .on_hover_text(&dir_full);
                if let Some(p) = picked_recent {
                    app.scan_paths(vec![p], false);
                }

                ui.add_space(8.0);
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

    let mut picked_val: Option<String> = None;
    let mut revert_to_keep = false;
    ui.horizontal(|ui| {
        if dirty {
            draw_inline_icon(ui, IconKind::DirtyDot, 10.0, dirty_color)
                .on_hover_text(s.editor_modified_field);
        }
        ui.add(egui::Label::new(egui::RichText::new(&label).small()).truncate());
        if dirty || (app.ws.selected_ids.len() > 1 && !is_keep) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if dirty
                    && small_icon_button(ui, IconKind::Revert, true)
                        .on_hover_text(s.editor_revert_field)
                        .clicked()
                {
                    revert_field_in_selection(app, &key, &label);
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
            });
        }
    });

    if kind == TagInputKind::Multiline {
        let buf = app.editor_buffers.entry(key.clone()).or_default();
        let mut edit = egui::TextEdit::multiline(buf)
            .desired_rows(desired_rows.max(1) as usize)
            .desired_width(f32::INFINITY);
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
        return false;
    }

    let edit_id = ui.make_persistent_id(("tag_panel_input", field_idx, &key));
    let has_focus = ui.ctx().memory(|m| m.has_focus(edit_id));
    let stroke = if has_focus {
        ui.visuals().selection.stroke
    } else {
        ui.visuals().widgets.inactive.bg_stroke
    };

    let mut text_changed = false;
    let frame_margin_x = 4.0;
    let chevron_w = 18.0;
    let inner_avail = (ui.available_width() - frame_margin_x * 2.0 - 2.0).max(36.0);
    let text_w = (inner_avail - chevron_w - 2.0).max(16.0);

    egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .stroke(stroke)
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(4, 1))
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let buf = app.editor_buffers.entry(key.clone()).or_default();
                let mut edit = egui::TextEdit::singleline(buf)
                    .id(edit_id)
                    .frame(egui::Frame::NONE)
                    .desired_width(text_w);
                if is_keep {
                    edit = edit.hint_text("<keep>");
                }
                if ui.add(edit).changed() {
                    text_changed = true;
                }

                ui.scope(|ui| {
                    let w = &mut ui.visuals_mut().widgets;
                    w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
                    w.inactive.bg_fill = egui::Color32::TRANSPARENT;
                    w.inactive.bg_stroke = egui::Stroke::NONE;
                    ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
                    ui.spacing_mut().interact_size = egui::vec2(chevron_w, 18.0);

                    ui.menu_button("▾", |ui| {
                        ui.set_min_width(170.0);
                        if app.ws.selected_ids.len() > 1 && ui.button("<keep>").clicked() {
                            revert_to_keep = true;
                            ui.close();
                        }
                        if ui.button("<blank>").clicked() {
                            picked_val = Some(String::new());
                            ui.close();
                        }
                        if kind == TagInputKind::GenreCombo {
                            let genres = collect_genre_options(app);
                            if !genres.is_empty() {
                                ui.separator();
                                krate_scroll_vertical(
                                    ui,
                                    ("editor_genre_combo", key.as_str()),
                                    Some(220.0),
                                    |ui| {
                                        for g in genres {
                                            if ui.button(&g).clicked() {
                                                picked_val = Some(g);
                                                ui.close();
                                            }
                                        }
                                    },
                                );
                            }
                        } else {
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
                                                picked_val = Some(hv);
                                                ui.close();
                                            }
                                        }
                                    },
                                );
                            }
                        }
                    })
                    .response
                    .on_hover_text("Pick <keep>, <blank>, or existing value");
                });
            });
        });

    if revert_to_keep {
        revert_field_in_selection(app, &key, &label);
        return false;
    }

    if let Some(g) = picked_val {
        app.editor_buffers.insert(key.clone(), g.clone());
        app.editor_keep.insert(key.clone(), false);
        apply_field_to_selection(app, &key, &label, &g, false);
        return true;
    }

    if text_changed {
        app.editor_keep.insert(key.clone(), false);
        let val = app.editor_buffers.get(&key).cloned().unwrap_or_default();
        apply_field_to_selection(app, &key, &label, &val, true);
        return true;
    }
    false
}

