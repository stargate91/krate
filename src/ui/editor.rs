use eframe::egui;

use crate::core::model::{CoverArt, FieldKey, MultiCoverSummary, MultiFieldValue, aggregate_field};
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, draw_inline_icon, small_icon_button};

fn sync_editor_buffers(app: &mut KrateApp) {
    app.editor_buffers.clear();
    app.editor_keep.clear();
    if app.selected_ids.is_empty() {
        app.editor_sync_needed = false;
        return;
    }

    for key in FieldKey::ALL {
        let iter = app
            .selected_ids
            .iter()
            .filter_map(|id| app.track_index_by_id.get(id).map(|&i| &app.tracks[i]));
        match aggregate_field(iter, key) {
            MultiFieldValue::Same(val) => {
                app.editor_buffers.insert(key, val);
                app.editor_keep.insert(key, false);
            }
            MultiFieldValue::Keep => {
                app.editor_buffers.insert(key, String::new());
                app.editor_keep.insert(key, true);
            }
        }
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
    if app.editor_sync_needed {
        sync_editor_buffers(app);
    }

    let selected_count = app.selected_ids.len();

    let panel_resp = egui::Panel::left("left_tag_editor")
        .resizable(true)
        .default_size(app.settings.editor_panel_width)
        .min_size(240.0)
        .max_size(480.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(4.0);
                if selected_count == 0 {
                    ui.heading("Tag szerkesztő");
                    ui.separator();
                    ui.label("Válassz ki egy vagy több sávot a táblázatból a szerkesztéshez.");
                    return;
                }

                if selected_count == 1 {
                    ui.heading("Tag szerkesztő (1 fájl)");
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
                    ui.heading(format!("Tag szerkesztő ({selected_count} fájl)"));
                    ui.label(
                        egui::RichText::new("Eltérő mezőknél <keep> aktív: csak a módosított mezők íródnak felül.")
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    );
                }

                ui.separator();

                let mut any_field_changed = false;
                let dirty_color = egui::Color32::from_rgb(235, 165, 50);

                let full_fields = [
                    FieldKey::Title,
                    FieldKey::Artist,
                    FieldKey::Album,
                    FieldKey::AlbumArtist,
                    FieldKey::Genre,
                    FieldKey::Year,
                ];

                for key in full_fields {
                    if render_field_row(app, ui, key, dirty_color) {
                        any_field_changed = true;
                    }
                }

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 8.0) * 0.5);
                        if render_field_row(app, ui, FieldKey::Track, dirty_color) {
                            any_field_changed = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        if render_field_row(app, ui, FieldKey::TrackTotal, dirty_color) {
                            any_field_changed = true;
                        }
                    });
                });

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 8.0) * 0.5);
                        if render_field_row(app, ui, FieldKey::Disc, dirty_color) {
                            any_field_changed = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        if render_field_row(app, ui, FieldKey::DiscTotal, dirty_color) {
                            any_field_changed = true;
                        }
                    });
                });

                if render_comment_row(app, ui, dirty_color) {
                    any_field_changed = true;
                }

                if any_field_changed {
                    app.view_dirty = true;
                    app.sort_needed = true;
                }

                ui.add_space(8.0);
                ui.separator();
                ui.strong("Borítókép");
                ui.add_space(4.0);

                render_cover_section(app, ui, dirty_color);
            });
        });

    app.settings.editor_panel_width = panel_resp.response.rect.width();
}

fn is_field_dirty_in_selection(app: &KrateApp, key: FieldKey) -> bool {
    app.selected_ids.iter().any(|id| {
        app.track_index_by_id
            .get(id)
            .is_some_and(|&idx| app.tracks[idx].is_field_dirty(key))
    })
}

fn apply_field_to_selection(app: &mut KrateApp, key: FieldKey, value: &str, coalesce: bool) {
    let mut ids: Vec<u64> = app.selected_ids.iter().copied().collect();
    ids.sort_unstable();
    let before = app.capture_snapshots(&ids);
    for &id in &ids {
        if let Some(&idx) = app.track_index_by_id.get(&id) {
            app.tracks[idx].current_tags.set(key, value.to_string());
        }
    }
    let coalesce_tag = if coalesce {
        Some((ids.first().copied().unwrap_or(0), key))
    } else {
        None
    };
    app.push_history(format!("{} szerkesztése", key.label()), before, coalesce_tag);
}

fn revert_field_in_selection(app: &mut KrateApp, key: FieldKey) {
    let ids: Vec<u64> = app.selected_ids.iter().copied().collect();
    let before = app.capture_snapshots(&ids);
    for &id in &ids {
        if let Some(&idx) = app.track_index_by_id.get(&id) {
            app.tracks[idx].revert_field(key);
        }
    }
    app.push_history(format!("{} visszaállítása", key.label()), before, None);
    app.editor_sync_needed = true;
    app.view_dirty = true;
    app.sort_needed = true;
}

fn render_field_row(
    app: &mut KrateApp,
    ui: &mut egui::Ui,
    key: FieldKey,
    dirty_color: egui::Color32,
) -> bool {
    let dirty = is_field_dirty_in_selection(app, key);
    let is_keep = app.editor_keep.get(&key).copied().unwrap_or(false);

    ui.horizontal(|ui| {
        if dirty {
            draw_inline_icon(ui, IconKind::DirtyDot, 10.0, dirty_color)
                .on_hover_text("Módosított mező (még nincs mentve)");
        }
        ui.label(egui::RichText::new(key.label()).small());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if dirty
                && small_icon_button(ui, IconKind::Revert, true)
                    .on_hover_text("Mező visszaállítása az eredeti értékre")
                    .clicked()
            {
                revert_field_in_selection(app, key);
            }
            if app.selected_ids.len() > 1
                && !is_keep
                && small_icon_button(ui, IconKind::Clear, true)
                    .on_hover_text("Mező kiürítése minden kijelölt fájlban")
                    .clicked()
            {
                app.editor_buffers.insert(key, String::new());
                app.editor_keep.insert(key, false);
                apply_field_to_selection(app, key, "", false);
                app.view_dirty = true;
            }
        });
    });

    let buf = app.editor_buffers.entry(key).or_default();
    let mut edit = egui::TextEdit::singleline(buf).desired_width(f32::INFINITY);
    if is_keep {
        edit = edit.hint_text("<keep>");
    }
    let resp = ui.add(edit);
    if resp.changed() {
        app.editor_keep.insert(key, false);
        let val = buf.clone();
        apply_field_to_selection(app, key, &val, true);
        return true;
    }
    false
}

fn render_comment_row(
    app: &mut KrateApp,
    ui: &mut egui::Ui,
    dirty_color: egui::Color32,
) -> bool {
    let key = FieldKey::Comment;
    let dirty = is_field_dirty_in_selection(app, key);
    let is_keep = app.editor_keep.get(&key).copied().unwrap_or(false);

    ui.horizontal(|ui| {
        if dirty {
            draw_inline_icon(ui, IconKind::DirtyDot, 10.0, dirty_color)
                .on_hover_text("Módosított mező (még nincs mentve)");
        }
        ui.label(egui::RichText::new(key.label()).small());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if dirty
                && small_icon_button(ui, IconKind::Revert, true)
                    .on_hover_text("Megjegyzés visszaállítása")
                    .clicked()
            {
                revert_field_in_selection(app, key);
            }
        });
    });

    let buf = app.editor_buffers.entry(key).or_default();
    let mut edit = egui::TextEdit::multiline(buf)
        .desired_rows(2)
        .desired_width(f32::INFINITY);
    if is_keep {
        edit = edit.hint_text("<keep>");
    }
    let resp = ui.add(edit);
    if resp.changed() {
        app.editor_keep.insert(key, false);
        let val = buf.clone();
        apply_field_to_selection(app, key, &val, true);
        return true;
    }
    false
}

fn render_cover_section(app: &mut KrateApp, ui: &mut egui::Ui, dirty_color: egui::Color32) {
    let cover_dirty = app.selected_ids.iter().any(|id| {
        app.track_index_by_id
            .get(id)
            .is_some_and(|&idx| app.tracks[idx].cover_edit.is_dirty())
    });

    let summary = app.summarize_selected_cover();
    let ctx = ui.ctx().clone();
    let preview_size = 180.0;

    ui.vertical_centered(|ui| {
        match &summary {
            MultiCoverSummary::SingleLoaded(art) => {
                let first_id = app.selected_ids.iter().next().copied().unwrap_or(0);
                if let Some(tex_id) = ensure_cover_texture(app, &ctx, art, first_id) {
                    ui.image((tex_id, egui::vec2(preview_size, preview_size)));
                }
                let dims = match (art.width, art.height) {
                    (Some(w), Some(h)) => format!("{w}×{h} px"),
                    _ => "Ismeretlen méret".to_string(),
                };
                ui.label(
                    egui::RichText::new(format!("{} • {} • {} KB", art.mime_type, dims, art.size_kb()))
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }
            MultiCoverSummary::SingleOnDisk => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(preview_size, 90.0));
                    ui.centered_and_justified(|ui| {
                        ui.label("Borító betöltése...");
                    });
                });
            }
            MultiCoverSummary::Mixed => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(preview_size, 90.0));
                    ui.centered_and_justified(|ui| {
                        ui.label("<keep> — Eltérő borítók");
                    });
                });
            }
            MultiCoverSummary::None | MultiCoverSummary::Empty => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(preview_size, 90.0));
                    ui.centered_and_justified(|ui| {
                        ui.label("Nincs beágyazott borító");
                    });
                });
            }
        }
    });

    if cover_dirty {
        ui.horizontal(|ui| {
            draw_inline_icon(ui, IconKind::DirtyDot, 10.0, dirty_color);
            ui.label(
                egui::RichText::new("Borító módosítva (nincs mentve)")
                    .small()
                    .color(dirty_color),
            );
        });
    }

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Csere...").clicked() {
            app.replace_selected_cover_from_dialog();
        }
        if ui
            .add_enabled(
                !matches!(summary, MultiCoverSummary::None | MultiCoverSummary::Empty),
                egui::Button::new("Törlés"),
            )
            .clicked()
        {
            app.apply_cover_to_selected(None);
            app.status_message = "Borító eltávolításra jelölve.".to_string();
        }
        if ui
            .add_enabled(
                matches!(summary, MultiCoverSummary::SingleLoaded(_)),
                egui::Button::new("Export..."),
            )
            .clicked()
        {
            app.export_selected_cover();
        }
        if cover_dirty
            && small_icon_button(ui, IconKind::Revert, true)
                .on_hover_text("Borító módosítás visszaállítása")
                .clicked()
        {
            let ids: Vec<u64> = app.selected_ids.iter().copied().collect();
            let before = app.capture_snapshots(&ids);
            for &id in &ids {
                if let Some(&idx) = app.track_index_by_id.get(&id) {
                    let orig = app.tracks[idx].original_has_cover;
                    app.tracks[idx].cover_edit =
                        crate::core::model::CoverEdit::Unchanged { has_cover: orig };
                }
            }
            app.push_history("Borító visszaállítása", before, None);
            app.cover_texture = None;
            app.view_dirty = true;
        }
    });
}
