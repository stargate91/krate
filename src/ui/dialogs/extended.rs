use eframe::egui;

use crate::core::io::{
    common_extended_field_suggestions, load_cover_from_image_file_typed, paste_cover_from_clipboard,
};
use crate::core::model::{CoverEdit, CoverKind, FieldKey};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, KrateApp};

fn apply_extended_changes(app: &mut KrateApp) {
    let s = app.strings();
    let ids = app.dialogs.extended_target_ids.clone();
    let before = app.capture_snapshots(&ids);
    let removed = app.dialogs.extended_removed.clone();
    let buffers = app.dialogs.extended_buffers.clone();
    let keep = app.dialogs.extended_keep.clone();
    let lyrics = app.dialogs.extended_lyrics.clone();
    let lyrics_keep = app.dialogs.extended_lyrics_keep;
    let covers_dirty = app.dialogs.extended_covers_dirty;
    let covers_keep = app.dialogs.extended_covers_keep;
    let new_covers = app.dialogs.extended_covers.clone();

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
            if covers_dirty && !covers_keep {
                app.tracks[idx].cover_edit = CoverEdit::Modified(new_covers.clone());
            }
        }
    }

    app.push_tag_history(s.hist_extended_tags, before, None);
    app.editor_sync_needed = true;
    app.view_dirty = true;
    app.sort_needed = true;
    app.cover_texture = None;
    app.status_message = format!("Updated extended tags on {} track(s).", ids.len());
    app.maybe_auto_save();
}

pub fn show_extended_tags(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;
    let mut nav_delta: Option<isize> = None;

    let win_title = if app.dialogs.extended_header_title.is_empty() {
        format!(
            "{} ({} file(s))",
            s.dlg_ext_title,
            app.dialogs.extended_target_ids.len()
        )
    } else {
        format!("{} — {}", s.dlg_ext_title, app.dialogs.extended_header_title)
    };

    egui::Window::new(win_title)
        .id(egui::Id::unique("extended_tags_window"))
        .open(&mut open)
        .default_width(860.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.dialogs.extended_tab, 0, s.dlg_ext_fields_tab);
                ui.selectable_value(&mut app.dialogs.extended_tab, 1, s.dlg_ext_lyrics_tab);
                if app.dialogs.extended_tab == 0 {
                    ui.separator();
                    ui.checkbox(
                        &mut app.dialogs.extended_show_empty_standard,
                        "Show empty standard fields",
                    );
                }
            });
            ui.separator();

            let multi_sel = app.dialogs.extended_target_ids.len() > 1;
            let show_empty = app.dialogs.extended_show_empty_standard;

            ui.columns(2, |cols| {
                if app.dialogs.extended_tab == 0 {
                    cols[0].label(
                        egui::RichText::new(s.dlg_ext_multi_hint)
                            .small()
                            .color(cols[0].visuals().weak_text_color()),
                    );
                    cols[0].add_space(4.0);

                    let keys: Vec<String> = app
                        .dialogs
                        .extended_buffers
                        .iter()
                        .filter(|(k, v)| {
                            k.as_str() != "UNSYNCEDLYRICS"
                                && !app.dialogs.extended_removed.contains(*k)
                                && (show_empty
                                    || !v.is_empty()
                                    || app.dialogs.extended_keep.get(*k).copied().unwrap_or(false)
                                    || FieldKey::from_name(k).is_none())
                        })
                        .map(|(k, _)| k.clone())
                        .collect();

                    let mut to_remove: Option<String> = None;
                    let mut to_dup: Option<String> = None;

                    egui::ScrollArea::vertical()
                        .id_salt("extended_fields_scroll")
                        .max_height(300.0)
                        .show(&mut cols[0], |ui| {
                            egui::Grid::new("extended_fields_grid")
                                .striped(true)
                                .num_columns(3)
                                .show(ui, |ui| {
                                    ui.strong(s.dlg_ext_field_name);
                                    ui.strong(s.dlg_ext_field_value);
                                    ui.label("");
                                    ui.end_row();

                                    for key in &keys {
                                        let is_keep = app
                                            .dialogs
                                            .extended_keep
                                            .get(key)
                                            .copied()
                                            .unwrap_or(false);
                                        ui.label(egui::RichText::new(key).monospace().strong());
                                        if let Some(buf) = app.dialogs.extended_buffers.get_mut(key) {
                                            let mut te = egui::TextEdit::singleline(buf)
                                                .desired_width(220.0);
                                            if is_keep {
                                                te = te.hint_text("<keep>");
                                            }
                                            if ui.add(te).changed() {
                                                app.dialogs
                                                    .extended_keep
                                                    .insert(key.clone(), false);
                                            }
                                        }
                                        ui.horizontal(|ui| {
                                            if ui
                                                .small_button("Edit")
                                                .on_hover_text("Multiline editor / rename field")
                                                .clicked()
                                            {
                                                app.dialogs.extended_edit_popup_orig_key =
                                                    Some(key.clone());
                                                app.dialogs.extended_edit_popup_name = key.clone();
                                                app.dialogs.extended_edit_popup_value = app
                                                    .dialogs
                                                    .extended_buffers
                                                    .get(key)
                                                    .cloned()
                                                    .unwrap_or_default();
                                            }
                                            if ui
                                                .small_button("+")
                                                .on_hover_text("Duplicate / append multi-value (\\\\)")
                                                .clicked()
                                            {
                                                to_dup = Some(key.clone());
                                            }
                                            if multi_sel
                                                && !is_keep
                                                && ui
                                                    .small_button("<keep>")
                                                    .on_hover_text("Revert field to <keep>")
                                                    .clicked()
                                            {
                                                app.dialogs.extended_keep.insert(key.clone(), true);
                                                app.dialogs
                                                    .extended_buffers
                                                    .insert(key.clone(), String::new());
                                            }
                                            if small_icon_button(ui, IconKind::Clear, true)
                                                .on_hover_text(s.dlg_ext_remove_field)
                                                .clicked()
                                            {
                                                to_remove = Some(key.clone());
                                            }
                                        });
                                        ui.end_row();
                                    }
                                });
                        });

                    if let Some(dk) = to_dup
                        && let Some(cur) = app.dialogs.extended_buffers.get_mut(&dk)
                    {
                        if cur.is_empty() {
                            cur.push_str("Value");
                        } else {
                            let first = cur.split(r"\\").next().unwrap_or(cur.as_str()).trim().to_string();
                            cur.push_str(r"\\");
                            cur.push_str(&first);
                        }
                        app.dialogs.extended_keep.insert(dk, false);
                    }
                    if let Some(rm_key) = to_remove {
                        app.dialogs.extended_removed.insert(rm_key.clone());
                        app.dialogs.extended_buffers.insert(rm_key.clone(), String::new());
                        app.dialogs.extended_keep.insert(rm_key, false);
                    }

                    cols[0].separator();
                    cols[0].strong(s.dlg_ext_add_field);
                    cols[0].horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("ext_field_preset")
                            .width(120.0)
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
                                .desired_width(105.0)
                                .hint_text("FIELD_NAME"),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.extended_new_value)
                                .desired_width(135.0)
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
                        .desired_rows(15);
                    if app.dialogs.extended_lyrics_keep {
                        te = te.hint_text("<keep> (lyrics differ across selected tracks)");
                    }
                    if cols[0].add(te).changed() {
                        app.dialogs.extended_lyrics_keep = false;
                    }
                }

                // Right column: Integrated Cover Art Panel (Mp3tag Alt+T style)
                cols[1].strong("Cover Art");
                if app.dialogs.extended_covers_keep {
                    cols[1].label(
                        egui::RichText::new("<keep> (covers differ across selected files)")
                            .small()
                            .color(egui::Color32::from_rgb(230, 180, 90)),
                    );
                }

                let cov_len = app.dialogs.extended_covers.len();
                if app.dialogs.extended_cover_idx >= cov_len && cov_len > 0 {
                    app.dialogs.extended_cover_idx = cov_len - 1;
                }
                if cov_len > 0 {
                    let c_idx = app.dialogs.extended_cover_idx;
                    let art = &mut app.dialogs.extended_covers[c_idx];
                    let tex_key = format!("ext_cov_{c_idx}_{}", art.data.len());
                    let tex_id = app
                        .dialogs
                        .extended_cover_textures
                        .entry(tex_key.clone())
                        .or_insert_with(|| {
                            let img = image::load_from_memory(&art.data)
                                .map(|i| i.thumbnail(220, 220).to_rgba8())
                                .unwrap_or_else(|_| image::RgbaImage::new(1, 1));
                            let sz = [img.width() as usize, img.height() as usize];
                            let cimg = egui::ColorImage::from_rgba_unmultiplied(sz, &img.into_raw());
                            ctx.load_texture(tex_key, cimg, egui::TextureOptions::LINEAR)
                        })
                        .id();
                    cols[1].image((tex_id, egui::vec2(170.0, 170.0)));

                    let dims = match (art.width, art.height) {
                        (Some(w), Some(h)) => format!("{w}x{h}"),
                        _ => "?".to_string(),
                    };
                    cols[1].label(
                        egui::RichText::new(format!(
                            "{}/{} — {} | {dims} | {} KB",
                            c_idx + 1,
                            cov_len,
                            art.mime_type,
                            art.size_kb()
                        ))
                        .small(),
                    );
                    cols[1].horizontal(|ui| {
                        ui.label("Type:");
                        let mut changed_kind = false;
                        egui::ComboBox::from_id_salt("ext_cov_kind")
                            .width(120.0)
                            .selected_text(art.pic_type.label())
                            .show_ui(ui, |ui| {
                                for k in CoverKind::ALL {
                                    if ui.selectable_value(&mut art.pic_type, k, k.label()).changed() {
                                        changed_kind = true;
                                    }
                                }
                            });
                        if changed_kind {
                            app.dialogs.extended_covers_dirty = true;
                            app.dialogs.extended_covers_keep = false;
                        }
                    });
                    cols[1].horizontal(|ui| {
                        ui.label("Desc:");
                        if ui
                            .add(egui::TextEdit::singleline(&mut art.description).desired_width(160.0))
                            .changed()
                        {
                            app.dialogs.extended_covers_dirty = true;
                            app.dialogs.extended_covers_keep = false;
                        }
                    });
                } else {
                    cols[1].label(
                        egui::RichText::new("No embedded cover art.")
                            .color(cols[1].visuals().weak_text_color()),
                    );
                }

                cols[1].add_space(4.0);
                cols[1].horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(cov_len > 1, egui::Button::new("<"))
                        .clicked()
                    {
                        app.dialogs.extended_cover_idx =
                            if app.dialogs.extended_cover_idx == 0 {
                                cov_len - 1
                            } else {
                                app.dialogs.extended_cover_idx - 1
                            };
                    }
                    if ui
                        .add_enabled(cov_len > 1, egui::Button::new(">"))
                        .clicked()
                    {
                        app.dialogs.extended_cover_idx =
                            (app.dialogs.extended_cover_idx + 1) % cov_len;
                    }
                    if ui.small_button("Add...").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Images", &["jpg", "jpeg", "png", "webp"])
                            .pick_file()
                        && let Ok(art) = load_cover_from_image_file_typed(&path, CoverKind::Front)
                    {
                        app.dialogs.extended_covers.push(art);
                        app.dialogs.extended_cover_idx = app.dialogs.extended_covers.len() - 1;
                        app.dialogs.extended_covers_dirty = true;
                        app.dialogs.extended_covers_keep = false;
                        app.dialogs.extended_cover_textures.clear();
                    }
                    if ui
                        .add_enabled(cov_len > 0, egui::Button::new("Replace...").small())
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Images", &["jpg", "jpeg", "png", "webp"])
                            .pick_file()
                        && let Ok(art) = load_cover_from_image_file_typed(&path, CoverKind::Front)
                    {
                        let idx = app.dialogs.extended_cover_idx;
                        app.dialogs.extended_covers[idx] = art;
                        app.dialogs.extended_covers_dirty = true;
                        app.dialogs.extended_covers_keep = false;
                        app.dialogs.extended_cover_textures.clear();
                    }
                    if ui.small_button("Paste").clicked()
                        && let Ok(art) = paste_cover_from_clipboard(CoverKind::Front)
                    {
                        app.dialogs.extended_covers.push(art);
                        app.dialogs.extended_cover_idx = app.dialogs.extended_covers.len() - 1;
                        app.dialogs.extended_covers_dirty = true;
                        app.dialogs.extended_covers_keep = false;
                        app.dialogs.extended_cover_textures.clear();
                    }
                    if ui
                        .add_enabled(cov_len > 0, egui::Button::new("Remove").small())
                        .clicked()
                    {
                        let idx = app.dialogs.extended_cover_idx;
                        app.dialogs.extended_covers.remove(idx);
                        app.dialogs.extended_cover_idx = app
                            .dialogs
                            .extended_cover_idx
                            .min(app.dialogs.extended_covers.len().saturating_sub(1));
                        app.dialogs.extended_covers_dirty = true;
                        app.dialogs.extended_covers_keep = false;
                        app.dialogs.extended_cover_textures.clear();
                    }
                    if ui
                        .add_enabled(cov_len > 0, egui::Button::new("Export...").small())
                        .clicked()
                    {
                        let art = &app.dialogs.extended_covers[app.dialogs.extended_cover_idx];
                        let ext = match art.mime_type.as_str() {
                            "image/png" => "png",
                            "image/webp" => "webp",
                            _ => "jpg",
                        };
                        if let Some(dest) = rfd::FileDialog::new()
                            .set_file_name(format!("cover.{ext}"))
                            .save_file()
                        {
                            let _ = std::fs::write(dest, art.data.as_ref());
                        }
                    }
                });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .button("<< Prev")
                    .on_hover_text("Apply changes and move to previous track")
                    .clicked()
                {
                    nav_delta = Some(-1);
                }
                if ui
                    .button(">> Next")
                    .on_hover_text("Apply changes and move to next track")
                    .clicked()
                {
                    nav_delta = Some(1);
                }
                ui.separator();
                if ui.button(s.btn_apply).clicked() {
                    should_apply = true;
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if let Some(orig_key) = app.dialogs.extended_edit_popup_orig_key.clone() {
        let mut pop_open = true;
        let mut save_pop = false;
        egui::Window::new(format!("Edit Field: {orig_key}"))
            .open(&mut pop_open)
            .default_width(480.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Field name:");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.extended_edit_popup_name)
                            .desired_width(220.0),
                    );
                });
                ui.label("Value (use \\\\ for multi-value items):");
                ui.add(
                    egui::TextEdit::multiline(&mut app.dialogs.extended_edit_popup_value)
                        .desired_width(f32::INFINITY)
                        .desired_rows(8),
                );
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        save_pop = true;
                    }
                    if ui.button(s.btn_close).clicked() {
                        app.dialogs.extended_edit_popup_orig_key = None;
                    }
                });
            });
        if save_pop {
            let new_key = app
                .dialogs
                .extended_edit_popup_name
                .trim()
                .to_ascii_uppercase();
            if !new_key.is_empty() {
                if new_key != orig_key {
                    app.dialogs.extended_removed.insert(orig_key.clone());
                    app.dialogs.extended_buffers.insert(orig_key, String::new());
                }
                app.dialogs.extended_removed.remove(&new_key);
                app.dialogs.extended_buffers.insert(
                    new_key.clone(),
                    app.dialogs.extended_edit_popup_value.clone(),
                );
                app.dialogs.extended_keep.insert(new_key, false);
            }
            app.dialogs.extended_edit_popup_orig_key = None;
        } else if !pop_open {
            app.dialogs.extended_edit_popup_orig_key = None;
        }
    }

    if let Some(delta) = nav_delta {
        apply_extended_changes(app);
        app.step_extended_tags_target(delta);
    } else if should_apply {
        apply_extended_changes(app);
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
