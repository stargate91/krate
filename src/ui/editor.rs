use eframe::egui;

use crate::core::model::{
    CoverArt, CoverEdit, CoverKind, FieldKey, MultiCoverSummary, Track,
};
use crate::core::settings::{FieldSize, TagInputKind, TagPanelFieldDef};
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, draw_inline_icon, small_icon_button};

const GENRE_PRESETS: &[&str] = &[
    "Alternative",
    "Ambient",
    "Blues",
    "Classical",
    "Country",
    "Dance",
    "Electronic",
    "Folk",
    "Funk",
    "Hip-Hop",
    "House",
    "Indie",
    "Jazz",
    "Metal",
    "Pop",
    "Punk",
    "R&B",
    "Reggae",
    "Rock",
    "Soul",
    "Soundtrack",
    "Synthwave",
    "Techno",
];

fn aggregate_field_dyn(tracks: &[&Track], field_name: &str) -> (String, bool) {
    let Some(first) = tracks.first() else {
        return (String::new(), false);
    };
    let val = first.current_tags.get_any(field_name);
    for t in &tracks[1..] {
        if t.current_tags.get_any(field_name) != val {
            return (String::new(), true);
        }
    }
    (val, false)
}

fn sync_editor_buffers(app: &mut KrateApp) {
    app.editor_buffers.clear();
    app.editor_keep.clear();
    if app.selected_ids.is_empty() {
        app.editor_sync_needed = false;
        return;
    }

    let selected: Vec<&Track> = app
        .selected_ids
        .iter()
        .filter_map(|id| app.track_index_by_id.get(id).map(|&i| &app.tracks[i]))
        .collect();

    for def in &app.settings.tag_panel_fields {
        let key = def.field_name.trim().to_ascii_uppercase();
        if key.is_empty() {
            continue;
        }
        let (mut val, mut keep) = aggregate_field_dyn(&selected, &key);
        let dv = def.default_value.trim();
        if !dv.is_empty() {
            if dv.eq_ignore_ascii_case("<blank>") && keep {
                val.clear();
                keep = false;
            } else if !dv.eq_ignore_ascii_case("<keep>")
                && !dv.eq_ignore_ascii_case("<blank>")
                && val.is_empty()
                && !keep
                && def.kind != TagInputKind::ReadOnlyInfo
                && def.kind != TagInputKind::Heading
            {
                val = dv.to_string();
            }
        }
        app.editor_buffers.insert(key.clone(), val);
        app.editor_keep.insert(key, keep);
    }
    app.editor_sync_needed = false;
}

fn ensure_cover_texture(
    app: &mut KrateApp,
    ctx: &egui::Context,
    art: &CoverArt,
    cache_key_id: u64,
) -> Option<egui::TextureId> {
    let data_len = art.data.len();
    if let Some((id, len, tex)) = &app.cover_texture
        && *id == cache_key_id
        && *len == data_len
    {
        return Some(tex.id());
    }

    let img = image::load_from_memory(&art.data).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let pixels = img.into_raw();
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
    let tex = ctx.load_texture(
        format!("cover_preview_{cache_key_id}_{data_len}"),
        color_image,
        egui::TextureOptions::LINEAR,
    );
    let tex_id = tex.id();
    app.cover_texture = Some((cache_key_id, data_len, tex));
    Some(tex_id)
}

pub fn show_editor_panel(app: &mut KrateApp, ui: &mut egui::Ui) {
    if !app.settings.show_tag_panel {
        return;
    }
    if app.editor_sync_needed {
        sync_editor_buffers(app);
    }

    let selected_count = app.selected_ids.len();
    let s = app.strings();

    let panel_resp = egui::Panel::left("left_tag_editor")
        .resizable(true)
        .default_size(app.settings.editor_panel_width)
        .min_size(240.0)
        .max_size(480.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(4.0);
                // Directory switcher + Subdirectories toggle
                ui.horizontal(|ui| {
                    let dir_display = app
                        .settings
                        .last_folder
                        .as_deref()
                        .and_then(|p| std::path::Path::new(p).file_name().and_then(|n| n.to_str()))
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
                    if let Some(&id) = app.selected_ids.iter().next()
                        && let Some(&idx) = app.track_index_by_id.get(&id)
                    {
                        let t = &app.tracks[idx];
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

                let fields: Vec<TagPanelFieldDef> = app
                    .settings
                    .tag_panel_fields
                    .iter()
                    .filter(|f| f.visible && !f.field_name.trim().is_empty())
                    .cloned()
                    .collect();

                let mut i = 0;
                while i < fields.len() {
                    let def = &fields[i];
                    if def.size == FieldSize::Half
                        && i + 1 < fields.len()
                        && fields[i + 1].size == FieldSize::Half
                    {
                        let left = &fields[i];
                        let right = &fields[i + 1];
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width((ui.available_width() - 8.0) * 0.5);
                                if render_panel_field(app, ui, left, dirty_color) {
                                    any_field_changed = true;
                                }
                            });
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                if render_panel_field(app, ui, right, dirty_color) {
                                    any_field_changed = true;
                                }
                            });
                        });
                        i += 2;
                    } else {
                        if render_panel_field(app, ui, def, dirty_color) {
                            any_field_changed = true;
                        }
                        i += 1;
                    }
                }

                if any_field_changed {
                    app.view_dirty = true;
                    app.sort_needed = true;
                }

                ui.add_space(6.0);
                let extra_dirty = app.selected_ids.iter().any(|id| {
                    app.track_index_by_id
                        .get(id)
                        .is_some_and(|&idx| !app.tracks[idx].extra_diffs().is_empty())
                });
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

fn is_field_dirty_in_selection(app: &KrateApp, field_name: &str) -> bool {
    app.selected_ids.iter().any(|id| {
        app.track_index_by_id.get(id).is_some_and(|&idx| {
            let t = &app.tracks[idx];
            t.current_tags.get_any(field_name) != t.original_tags.get_any(field_name)
        })
    })
}

fn field_display_label(app: &KrateApp, def: &TagPanelFieldDef) -> String {
    let s = app.strings();
    if let Some(fk) = FieldKey::from_name(&def.field_name) {
        let default_en = match fk {
            FieldKey::Year => "Year / Date",
            _ => fk.label(),
        };
        if def.label.eq_ignore_ascii_case(default_en) || def.label.eq_ignore_ascii_case(fk.label()) {
            return s.field_label(fk).to_string();
        }
    }
    def.label.clone()
}

fn apply_field_to_selection(
    app: &mut KrateApp,
    field_name: &str,
    label: &str,
    value: &str,
    coalesce: bool,
) {
    let s = app.strings();
    let mut ids: Vec<u64> = app.selected_ids.iter().copied().collect();
    ids.sort_unstable();
    let before = app.capture_snapshots(&ids);
    for &id in &ids {
        if let Some(&idx) = app.track_index_by_id.get(&id) {
            app.tracks[idx]
                .current_tags
                .set_any(field_name, value.to_string());
        }
    }
    let coalesce_tag = if coalesce {
        FieldKey::from_name(field_name).map(|fk| (ids.first().copied().unwrap_or(0), fk))
    } else {
        None
    };
    app.push_tag_history(
        format!("{label} {}", s.hist_edit_suffix),
        before,
        coalesce_tag,
    );
}

fn revert_field_in_selection(app: &mut KrateApp, field_name: &str, label: &str) {
    let s = app.strings();
    let ids: Vec<u64> = app.selected_ids.iter().copied().collect();
    let before = app.capture_snapshots(&ids);
    for &id in &ids {
        if let Some(&idx) = app.track_index_by_id.get(&id) {
            let orig = app.tracks[idx].original_tags.get_any(field_name);
            app.tracks[idx].current_tags.set_any(field_name, orig);
        }
    }
    app.push_tag_history(format!("{label} {}", s.hist_revert_suffix), before, None);
    app.editor_sync_needed = true;
    app.view_dirty = true;
    app.sort_needed = true;
}

fn collect_genre_options(app: &KrateApp) -> Vec<String> {
    let mut out: Vec<String> = app.settings.custom_genres.clone();
    if !app.settings.use_only_custom_genres {
        for &g in GENRE_PRESETS {
            if !out.iter().any(|existing| existing.eq_ignore_ascii_case(g)) {
                out.push(g.to_string());
            }
        }
    }
    out
}

fn collect_field_history_values(app: &KrateApp, field_name: &str) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    for tr in app.tracks.iter().take(5000) {
        let v = tr.current_tags.get_any(field_name);
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            seen.insert(trimmed.to_string());
            if seen.len() >= 80 {
                break;
            }
        }
    }
    seen.into_iter().collect()
}

fn render_panel_field(
    app: &mut KrateApp,
    ui: &mut egui::Ui,
    def: &TagPanelFieldDef,
    dirty_color: egui::Color32,
) -> bool {
    let s = app.strings();
    if def.kind == TagInputKind::Heading {
        ui.add_space(4.0);
        ui.strong(&def.label);
        ui.separator();
        return false;
    }

    if def.kind == TagInputKind::ReadOnlyInfo {
        let expr = if !def.default_value.trim().is_empty() {
            def.default_value.as_str()
        } else {
            def.field_name.as_str()
        };
        let mut display = String::new();
        let mut mixed = false;
        for (i, id) in app.selected_ids.iter().enumerate() {
            if let Some(&idx) = app.track_index_by_id.get(id) {
                let val = crate::core::pattern::format_track_template(
                    &app.tracks[idx],
                    i + 1,
                    app.selected_ids.len(),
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

    let key = def.field_name.trim().to_ascii_uppercase();
    let label = field_display_label(app, def);
    let dirty = is_field_dirty_in_selection(app, &key);
    let is_keep = app.editor_keep.get(&key).copied().unwrap_or(false);

    if def.kind == TagInputKind::Checkbox {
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
            if def.kind == TagInputKind::GenreCombo {
                let genres = collect_genre_options(app);
                egui::ComboBox::from_id_salt(("genre_presets_combo", &key))
                    .width(18.0)
                    .selected_text("")
                    .show_ui(ui, |ui| {
                        for g in &genres {
                            if ui.selectable_label(false, g).clicked() {
                                genre_picked = Some(g.clone());
                            }
                        }
                    });
            } else {
                if def.kind == TagInputKind::Text {
                    let hist_vals = collect_field_history_values(app, &key);
                    if !hist_vals.is_empty() || app.selected_ids.len() > 1 {
                        ui.menu_button("▾", |ui| {
                            ui.set_min_width(180.0);
                            if app.selected_ids.len() > 1 && ui.button("<keep>").clicked() {
                                revert_to_keep = true;
                                ui.close();
                            }
                            if ui.button("<blank>").clicked() {
                                history_picked = Some(String::new());
                                ui.close();
                            }
                            if !hist_vals.is_empty() {
                                ui.separator();
                                egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                                    for hv in hist_vals {
                                        if ui.button(&hv).clicked() {
                                            history_picked = Some(hv);
                                            ui.close();
                                        }
                                    }
                                });
                            }
                        })
                        .response
                        .on_hover_text("Pick <keep>, <blank>, or existing value");
                    }
                }
                if app.selected_ids.len() > 1
                    && !is_keep
                    && small_icon_button(ui, IconKind::Clear, true)
                        .on_hover_text(s.editor_clear_field)
                        .clicked()
                {
                    app.editor_buffers.insert(key.clone(), String::new());
                    app.editor_keep.insert(key.clone(), false);
                    apply_field_to_selection(app, &key, &label, "", false);
                    app.view_dirty = true;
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
    let mut edit = if def.kind == TagInputKind::Multiline {
        egui::TextEdit::multiline(buf)
            .desired_rows(def.desired_rows.max(1) as usize)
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

fn render_cover_section(app: &mut KrateApp, ui: &mut egui::Ui, dirty_color: egui::Color32) {
    let s = app.strings();
    let cover_dirty = app.selected_ids.iter().any(|id| {
        app.track_index_by_id
            .get(id)
            .is_some_and(|&idx| app.tracks[idx].cover_edit.is_dirty())
    });

    let summary = app.summarize_selected_cover();
    let ctx = ui.ctx().clone();
    let preview_size = 180.0;

    let mut set_kind: Option<(usize, CoverKind)> = None;
    let mut ctx_action: Option<CoverCtxAction> = None;
    let has_cover_any = !matches!(summary, MultiCoverSummary::None | MultiCoverSummary::Empty);
    let single_loaded_art = match &summary {
        MultiCoverSummary::SingleLoaded(arts) if !arts.is_empty() => Some((
            arts.clone(),
            app.selected_cover_idx.min(arts.len().saturating_sub(1)),
        )),
        _ => None,
    };

    let render_cover_ctx = |ui: &mut egui::Ui, ctx_action: &mut Option<CoverCtxAction>| {
        if ui.button("Add Cover...").clicked() {
            *ctx_action = Some(CoverCtxAction::Add);
            ui.close();
        }
        if ui.button("Replace Cover...").clicked() {
            *ctx_action = Some(CoverCtxAction::Replace);
            ui.close();
        }
        if ui
            .add_enabled(single_loaded_art.is_some(), egui::Button::new("Extract Cover..."))
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Extract);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(single_loaded_art.is_some(), egui::Button::new("Copy Cover"))
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Copy);
            ui.close();
        }
        if ui.button("Paste Cover").clicked() {
            *ctx_action = Some(CoverCtxAction::Paste);
            ui.close();
        }
        if ui
            .add_enabled(has_cover_any, egui::Button::new("Remove Cover"))
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Remove);
            ui.close();
        }
        ui.separator();
        if ui.button("Search Cover Online...").clicked() {
            *ctx_action = Some(CoverCtxAction::SearchOnline);
            ui.close();
        }
        if ui.button("Manage Covers...").clicked() {
            *ctx_action = Some(CoverCtxAction::Manage);
            ui.close();
        }
        if let Some((_, cur_idx)) = &single_loaded_art {
            ui.menu_button("Set Cover Type", |ui| {
                for kind in CoverKind::ALL {
                    if ui.button(kind.label()).clicked() {
                        *ctx_action = Some(CoverCtxAction::SetKind(*cur_idx, kind));
                        ui.close();
                    }
                }
            });
        }
    };

    let box_resp = ui.vertical_centered(|ui| {
        match &summary {
            MultiCoverSummary::SingleLoaded(arts) => {
                if arts.is_empty() {
                    let r = egui::Frame::group(ui.style())
                        .show(ui, |ui| {
                            ui.set_min_size(egui::vec2(preview_size, 90.0));
                            ui.centered_and_justified(|ui| {
                                ui.label(s.editor_cover_none);
                            });
                        })
                        .response
                        .interact(egui::Sense::click());
                    r.context_menu(|ui| render_cover_ctx(ui, &mut ctx_action));
                    return;
                }
                if app.selected_cover_idx >= arts.len() {
                    app.selected_cover_idx = 0;
                }
                let cover_idx = app.selected_cover_idx;
                let art = &arts[cover_idx];
                let first_id = app.selected_ids.iter().next().copied().unwrap_or(0);
                let cache_id = first_id.wrapping_mul(31).wrapping_add(cover_idx as u64);
                if let Some(tex_id) = ensure_cover_texture(app, &ctx, art, cache_id) {
                    let img_resp = ui
                        .add(
                            egui::Image::new((tex_id, egui::vec2(preview_size, preview_size)))
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text("Click to zoom; right-click for cover menu");
                    if img_resp.clicked() {
                        app.dialogs.cover_zoom_open = true;
                    }
                    img_resp.context_menu(|ui| render_cover_ctx(ui, &mut ctx_action));
                }
                let dims = match (art.width, art.height) {
                    (Some(w), Some(h)) => format!("{w}x{h} px"),
                    _ => s.editor_cover_unknown_dims.to_string(),
                };
                ui.label(
                    egui::RichText::new(format!(
                        "{} | {} | {} KB",
                        art.mime_type,
                        dims,
                        art.size_kb()
                    ))
                    .small()
                    .color(ui.visuals().weak_text_color()),
                );

                if arts.len() > 1 {
                    ui.horizontal(|ui| {
                        if ui.small_button("<").clicked() {
                            app.selected_cover_idx = if cover_idx == 0 {
                                arts.len() - 1
                            } else {
                                cover_idx - 1
                            };
                            app.cover_texture = None;
                        }
                        ui.label(format!("{}/{}", cover_idx + 1, arts.len()));
                        if ui.small_button(">").clicked() {
                            app.selected_cover_idx = (cover_idx + 1) % arts.len();
                            app.cover_texture = None;
                        }
                    });
                }

                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(s.editor_cover_kind).small());
                    let current_kind = art.pic_type;
                    let mut chosen = current_kind;
                    egui::ComboBox::from_id_salt("editor_cover_kind_combo")
                        .width(120.0)
                        .selected_text(current_kind.label())
                        .show_ui(ui, |ui| {
                            for kind in CoverKind::ALL {
                                ui.selectable_value(&mut chosen, kind, kind.label());
                            }
                        });
                    if chosen != current_kind {
                        set_kind = Some((cover_idx, chosen));
                    }
                });
            }
            MultiCoverSummary::SingleOnDisk => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(preview_size, 90.0));
                    ui.centered_and_justified(|ui| {
                        ui.label(s.editor_cover_loading);
                    });
                });
            }
            MultiCoverSummary::Mixed => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(preview_size, 90.0));
                    ui.centered_and_justified(|ui| {
                        ui.label(s.editor_cover_mixed);
                    });
                });
            }
            MultiCoverSummary::None | MultiCoverSummary::Empty => {
                let r = egui::Frame::group(ui.style())
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(preview_size, 90.0));
                        ui.centered_and_justified(|ui| {
                            ui.label(s.editor_cover_none);
                        });
                    })
                    .response
                    .interact(egui::Sense::click());
                r.context_menu(|ui| render_cover_ctx(ui, &mut ctx_action));
            }
        }
    });
    app.cover_drop_rect = Some(box_resp.response.rect);

    if let Some((idx, kind)) = set_kind {
        app.set_selected_cover_kind(idx, kind);
    }
    if let Some(act) = ctx_action {
        match act {
            CoverCtxAction::Add => app.replace_selected_cover_from_dialog(true),
            CoverCtxAction::Replace => app.replace_selected_cover_from_dialog(false),
            CoverCtxAction::Extract => app.export_selected_cover(),
            CoverCtxAction::Copy => app.copy_selected_cover(),
            CoverCtxAction::Paste => app.paste_cover_to_selected(false),
            CoverCtxAction::Remove => app.remove_current_cover_from_selected(),
            CoverCtxAction::Manage => app.open_manage_covers_dialog(),
            CoverCtxAction::SearchOnline => app.open_online_cover_search(),
            CoverCtxAction::SetKind(idx, kind) => app.set_selected_cover_kind(idx, kind),
        }
    }

    if app.dialogs.cover_zoom_open
        && let Some((arts, cover_idx)) = &single_loaded_art
        && let Some(art) = arts.get(*cover_idx).cloned()
    {
        let first_id = app.selected_ids.iter().next().copied().unwrap_or(0);
        let cache_id = first_id.wrapping_mul(31).wrapping_add(*cover_idx as u64);
        if let Some(tex_id) = ensure_cover_texture(app, &ctx, &art, cache_id) {
            let mut zoom_open = true;
            egui::Window::new("Cover Art Lightbox")
                .open(&mut zoom_open)
                .collapsible(false)
                .resizable(true)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(&ctx, |ui| {
                    let w = art.width.unwrap_or(500) as f32;
                    let h = art.height.unwrap_or(500) as f32;
                    let scale = (560.0 / w.max(h)).min(1.0);
                    ui.image((tex_id, egui::vec2(w * scale, h * scale)));
                    ui.label(format!(
                        "{} | {}x{} px | {} KB | {}",
                        art.pic_type.label(),
                        art.width.unwrap_or(0),
                        art.height.unwrap_or(0),
                        art.size_kb(),
                        art.mime_type
                    ));
                });
            if !zoom_open {
                app.dialogs.cover_zoom_open = false;
            }
        }
    }

    if cover_dirty {
        ui.horizontal(|ui| {
            draw_inline_icon(ui, IconKind::DirtyDot, 10.0, dirty_color);
            ui.label(
                egui::RichText::new(s.editor_cover_dirty)
                    .small()
                    .color(dirty_color),
            );
        });
    }

    ui.add_space(4.0);
    let has_cover = !matches!(summary, MultiCoverSummary::None | MultiCoverSummary::Empty);
    let single_loaded = matches!(summary, MultiCoverSummary::SingleLoaded(_));

    ui.horizontal_wrapped(|ui| {
        if ui.button(s.editor_cover_replace).clicked() {
            app.replace_selected_cover_from_dialog(false);
        }
        if ui.button(s.editor_cover_add).clicked() {
            app.replace_selected_cover_from_dialog(true);
        }
        if ui
            .add_enabled(single_loaded, egui::Button::new(s.editor_cover_copy))
            .clicked()
        {
            app.copy_selected_cover();
        }
        if ui.button(s.editor_cover_paste).clicked() {
            app.paste_cover_to_selected(false);
        }
        if ui
            .add_enabled(has_cover, egui::Button::new(s.editor_cover_remove))
            .clicked()
        {
            app.remove_current_cover_from_selected();
        }
        if ui
            .add_enabled(single_loaded, egui::Button::new(s.editor_cover_export))
            .clicked()
        {
            app.export_selected_cover();
        }
        if ui.button("Manage...").clicked() {
            app.open_manage_covers_dialog();
        }
        if cover_dirty
            && small_icon_button(ui, IconKind::Revert, true)
                .on_hover_text(s.editor_cover_revert)
                .clicked()
        {
            let ids: Vec<u64> = app.selected_ids.iter().copied().collect();
            let before = app.capture_snapshots(&ids);
            for &id in &ids {
                if let Some(&idx) = app.track_index_by_id.get(&id) {
                    let orig = app.tracks[idx].original_cover_count;
                    app.tracks[idx].cover_edit = CoverEdit::Unchanged { cover_count: orig };
                }
            }
            app.push_tag_history(s.hist_cover_revert, before, None);
            app.selected_cover_idx = 0;
            app.cover_texture = None;
            app.view_dirty = true;
        }
    });
}

enum CoverCtxAction {
    Add,
    Replace,
    Extract,
    Copy,
    Paste,
    Remove,
    Manage,
    SearchOnline,
    SetKind(usize, CoverKind),
}
