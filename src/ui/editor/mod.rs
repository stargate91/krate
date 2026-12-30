mod cover_menu;
mod cover_section;
mod dir_switcher;
mod state;

pub use state::EditorPanelState;

use std::time::Duration;

use eframe::egui;

use crate::core::settings::{FieldSize, TagInputKind};
use crate::core::sort::field_affects_sort;
use crate::ui::KrateApp;
use crate::ui::combo_input::combo_text_input;
use crate::ui::icons::{IconKind, draw_inline_icon, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical;

use cover_section::render_cover_section;
use dir_switcher::render_directory_switcher;
use state::{
    apply_field_to_selection, collect_genre_options,
    field_display_label, format_readonly_info_value, is_field_dirty_in_selection,
    revert_field_in_selection, sync_editor_buffers,
};

enum FieldChange {
    None,
    Typing { field_upper: String, lost_focus: bool },
    Immediate { field_upper: String },
}

fn apply_field_change_refresh(app: &mut KrateApp, ui: &egui::Ui, change: FieldChange) {
    let (field_upper, debounce) = match change {
        FieldChange::None => return,
        FieldChange::Typing {
            field_upper,
            lost_focus,
        } => (field_upper, !lost_focus),
        FieldChange::Immediate { field_upper } => (field_upper, false),
    };

    let filter_active = app.settings.ui.show_only_dirty
        || (app.settings.ui.show_filter_bar && !app.ws.filter_query.trim().is_empty());
    let affects_sort = !app.ws.manual_order_mode
        && field_affects_sort(&app.ws.sort_stack, &app.settings.ui.column_defs, &field_upper);

    if !filter_active && !affects_sort {
        if !debounce {
            app.ws.flush_pending_coalesce();
        }
        return;
    }

    if debounce {
        app.editor.schedule_view_refresh(affects_sort);
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    } else {
        app.editor.pending_view_refresh = None;
        app.ws.flush_pending_coalesce();
        app.ws.view_dirty = true;
        if affects_sort {
            app.ws.sort_needed = true;
        }
    }
}

pub fn show_editor_panel(app: &mut KrateApp, ui: &mut egui::Ui) {
    if !app.settings.ui.show_tag_panel {
        return;
    }
    if app.editor.sync_needed {
        sync_editor_buffers(&mut app.editor, &app.ws, &app.settings);
    }

    let selected_count = app.ws.selected_ids.len();
    let s = app.strings();

    let panel_resp = egui::Panel::left("left_tag_editor")
        .resizable(true)
        .default_size(app.settings.ui.editor_panel_width)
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

                let dirty_color = rack_ui::theme_tokens(ui.ctx()).warn;

                let visible_indices: Vec<usize> = app
                    .settings
                    .ui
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
                            let sz = app.settings.ui.tag_panel_fields[visible_indices[i]].size;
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
                            let sz = app.settings.ui.tag_panel_fields[idx].size;
                            if sz == FieldSize::Full {
                                let ch = render_panel_field(app, ui, idx, dirty_color);
                                apply_field_change_refresh(app, ui, ch);
                            } else {
                                let w = (ui.available_width() * sz.row_weight()).clamp(84.0, ui.available_width());
                                ui.vertical(|ui| {
                                    ui.set_min_width(w);
                                    ui.set_max_width(w);
                                    let ch = render_panel_field(app, ui, idx, dirty_color);
                                    apply_field_change_refresh(app, ui, ch);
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
                                        * (app.settings.ui.tag_panel_fields[idx].size.row_weight()
                                            / norm))
                                        .max(40.0);
                                    ui.vertical(|ui| {
                                        ui.set_min_width(w);
                                        ui.set_max_width(w);
                                        let ch = render_panel_field(app, ui, idx, dirty_color);
                                        apply_field_change_refresh(app, ui, ch);
                                    });
                                }
                            });
                        }
                    }
                });

                ui.add_space(4.0);
                render_directory_switcher(app, ui);
                ui.add_space(8.0);
                render_cover_section(app, ui, dirty_color);
            });
        });

    app.settings.ui.editor_panel_width = panel_resp.response.rect.width();
}

fn render_panel_field(
    app: &mut KrateApp,
    ui: &mut egui::Ui,
    field_idx: usize,
    dirty_color: egui::Color32,
) -> FieldChange {
    let s = app.strings();
    let kind = app.settings.ui.tag_panel_fields[field_idx].kind;
    let desired_rows = app.settings.ui.tag_panel_fields[field_idx].desired_rows;
    if kind == TagInputKind::Heading {
        ui.add_space(4.0);
        ui.strong(&app.settings.ui.tag_panel_fields[field_idx].label);
        ui.separator();
        return FieldChange::None;
    }

    if kind == TagInputKind::ReadOnlyInfo {
        let rev = (app.ws.content_rev, app.ws.selected_ids.len());
        if app.editor.readonly_cache_rev != rev {
            app.editor.readonly_cache.clear();
            app.editor.readonly_cache_rev = rev;
        }
        let def = &app.settings.ui.tag_panel_fields[field_idx];
        let display = if let Some(cached) = app.editor.readonly_cache.get(&field_idx) {
            cached.as_str()
        } else {
            let val = format_readonly_info_value(&app.ws, def);
            app.editor.readonly_cache.insert(field_idx, val);
            app.editor
                .readonly_cache
                .get(&field_idx)
                .map(String::as_str)
                .unwrap_or("")
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&def.label).small());
            ui.label(
                egui::RichText::new(display)
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
        });
        return FieldChange::None;
    }

    let key = app.settings.ui.tag_panel_fields[field_idx]
        .field_name
        .trim()
        .to_ascii_uppercase();
    let label = field_display_label(app, &app.settings.ui.tag_panel_fields[field_idx]);
    let dirty = is_field_dirty_in_selection(&app.editor, &key);
    let is_keep = app.editor.keep.get(&key).copied().unwrap_or(false);

    if kind == TagInputKind::Checkbox {
        let cur_val = app.editor.buffers.get(&key).map(String::as_str).unwrap_or("");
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
                app.editor.buffers.insert(key.clone(), new_val.to_string());
                app.editor.keep.insert(key.clone(), false);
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
        return if changed {
            FieldChange::Immediate { field_upper: key }
        } else {
            FieldChange::None
        };
    }

    let mut picked_val: Option<String> = None;
    let mut revert_to_keep = false;
    let mut clear_clicked = false;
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
                    app.editor.buffers.insert(key.clone(), String::new());
                    app.editor.keep.insert(key.clone(), false);
                    apply_field_to_selection(app, &key, &label, "", false);
                    clear_clicked = true;
                }
            });
        }
    });

    if kind == TagInputKind::Multiline {
        let buf = app.editor.buffers.entry(key.clone()).or_default();
        let mut edit = egui::TextEdit::multiline(buf)
            .desired_rows(desired_rows.max(1) as usize)
            .desired_width(f32::INFINITY);
        if is_keep {
            edit = edit.hint_text("<keep>");
        }
        let resp = ui.add(edit);
        if resp.changed() {
            app.editor.keep.insert(key.clone(), false);
            let val = buf.clone();
            apply_field_to_selection(app, &key, &label, &val, true);
            return FieldChange::Typing {
                field_upper: key,
                lost_focus: resp.lost_focus(),
            };
        }
        if resp.lost_focus() {
            app.ws.flush_pending_coalesce();
            if let Some(needs_sort) = app.editor.take_due_view_refresh(true) {
                app.ws.view_dirty = true;
                if needs_sort {
                    app.ws.sort_needed = true;
                }
            }
        }
        return if clear_clicked {
            FieldChange::Immediate { field_upper: key }
        } else {
            FieldChange::None
        };
    }

    let edit_id = ui.make_persistent_id(("tag_panel_input", field_idx, &key));
    let mut buf = app.editor.buffers.remove(&key).unwrap_or_default();
    let resp = combo_text_input(
        ui,
        edit_id,
        &mut buf,
        None,
        is_keep.then_some("<keep>"),
        "Pick <keep>, <blank>, or existing value",
        170.0,
        |ui, _popup_w| {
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
                let hist_vals = app.editor.get_or_collect_field_history(
                    &app.ws,
                    app.persistence.db.as_ref(),
                    &key,
                );
                if !hist_vals.is_empty() {
                    ui.separator();
                    krate_scroll_vertical(
                        ui,
                        ("editor_field_hist", key.as_str()),
                        Some(200.0),
                        |ui| {
                            for hv in hist_vals {
                                if ui.button(hv).clicked() {
                                    picked_val = Some(hv.clone());
                                    ui.close();
                                }
                            }
                        },
                    );
                }
            }
        },
    );
    let text_changed = resp.changed();
    let lost_focus = resp.lost_focus();
    app.editor.buffers.insert(key.clone(), buf);

    if revert_to_keep {
        revert_field_in_selection(app, &key, &label);
        return FieldChange::None;
    }

    if let Some(g) = picked_val {
        app.editor.buffers.insert(key.clone(), g.clone());
        app.editor.keep.insert(key.clone(), false);
        apply_field_to_selection(app, &key, &label, &g, false);
        return FieldChange::Immediate { field_upper: key };
    }

    if text_changed {
        app.editor.keep.insert(key.clone(), false);
        let val = app.editor.buffers.get(&key).cloned().unwrap_or_default();
        apply_field_to_selection(app, &key, &label, &val, true);
        return FieldChange::Typing {
            field_upper: key,
            lost_focus,
        };
    }

    if lost_focus {
        app.ws.flush_pending_coalesce();
        if let Some(needs_sort) = app.editor.take_due_view_refresh(true) {
            app.ws.view_dirty = true;
            if needs_sort {
                app.ws.sort_needed = true;
            }
        }
    }

    if clear_clicked {
        FieldChange::Immediate { field_upper: key }
    } else {
        FieldChange::None
    }
}

