use eframe::egui;

use crate::core::model::{CoverArt, CoverEdit, CoverKind, MultiCoverSummary};
use crate::ui::KrateApp;
use crate::ui::cover_preview::{load_cover_texture_from_bytes, show_cover_lightbox_window};
use crate::ui::icons::{IconKind, draw_inline_icon, small_icon_button};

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

    let tex = load_cover_texture_from_bytes(
        ctx,
        format!("cover_preview_{cache_key_id}_{data_len}"),
        &art.data,
        Some(360),
    )?;
    let tex_id = tex.id();
    app.cover_texture = Some((cache_key_id, data_len, tex));
    Some(tex_id)
}

fn ensure_cover_zoom_texture(
    app: &mut KrateApp,
    ctx: &egui::Context,
    art: &CoverArt,
    cache_key_id: u64,
) -> Option<egui::TextureId> {
    let data_len = art.data.len();
    if let Some((id, len, tex)) = &app.cover_zoom_texture
        && *id == cache_key_id
        && *len == data_len
    {
        return Some(tex.id());
    }

    let tex = load_cover_texture_from_bytes(
        ctx,
        format!("cover_zoom_{cache_key_id}_{data_len}"),
        &art.data,
        None,
    )?;
    let tex_id = tex.id();
    app.cover_zoom_texture = Some((cache_key_id, data_len, tex));
    Some(tex_id)
}

pub(super) fn render_cover_section(
    app: &mut KrateApp,
    ui: &mut egui::Ui,
    dirty_color: egui::Color32,
) {
    let s = app.strings();
    let cover_dirty = app.ws.selected_ids.iter().any(|id| {
        app.ws
            .track_by_id(*id)
            .is_some_and(|t| t.cover_edit.is_dirty())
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
                let first_id = app.ws.selected_ids.iter().next().copied().unwrap_or(0);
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
        let first_id = app.ws.selected_ids.iter().next().copied().unwrap_or(0);
        let cache_id = first_id.wrapping_mul(31).wrapping_add(*cover_idx as u64);
        if let Some(tex_id) = ensure_cover_zoom_texture(app, &ctx, &art, cache_id) {
            show_cover_lightbox_window(
                &ctx,
                "Cover Art Lightbox",
                tex_id,
                &art,
                560.0,
                &mut app.dialogs.cover_zoom_open,
            );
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
            let ids: Vec<u64> = app.ws.selected_ids.iter().copied().collect();
            let before = app.ws.capture_snapshots(&ids);
            for &id in &ids {
                if let Some(tr) = app.ws.track_by_id_mut(id) {
                    let orig = tr.original_cover_count;
                    tr.cover_edit = CoverEdit::Unchanged { cover_count: orig };
                }
            }
            app.ws.push_tag_history(s.hist_cover_revert, before, None);
            app.selected_cover_idx = 0;
            app.cover_texture = None;
            app.ws.view_dirty = true;
        }
    });
}

