use eframe::egui;

use crate::core::model::{CoverArt, MultiCoverSummary};
use crate::ui::KrateApp;
use crate::ui::cover_preview::{
    aspect_cover_size, load_cover_texture_from_bytes, show_cover_description_modal,
    show_cover_lightbox_window,
};
use crate::ui::icons::{IconKind, draw_inline_icon, small_icon_button};

use super::cover_menu::{
    CoverCtxAction, CoverMenuState, dispatch_cover_ctx_action, render_cover_context_menu,
};

fn ensure_cover_texture(
    app: &mut KrateApp,
    ctx: &egui::Context,
    art: &CoverArt,
) -> Option<egui::TextureId> {
    app.covers.thumb_cache.get_or_upload_arc(ctx, &art.data)
}

fn ensure_cover_zoom_texture(
    app: &mut KrateApp,
    ctx: &egui::Context,
    art: &CoverArt,
    cache_key_id: u64,
) -> Option<egui::TextureId> {
    let data_len = art.data.len();
    if let Some((id, len, tex)) = &app.covers.zoom_texture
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
    app.covers.zoom_texture = Some((cache_key_id, data_len, tex));
    Some(tex_id)
}

fn paint_disc_placeholder(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let p = ui.painter();
    let bg = ui.visuals().extreme_bg_color;
    let border = ui.visuals().widgets.noninteractive.bg_stroke;
    p.rect(rect, 3.0, bg, border, egui::StrokeKind::Inside);

    let center = rect.center();
    let r_outer = size * 0.28;
    let r_inner = size * 0.08;
    let disc_col = ui.visuals().weak_text_color().gamma_multiply(0.55);
    p.circle_filled(center, r_outer, disc_col);
    p.circle_filled(center, r_inner, bg);
    p.circle_stroke(center, r_inner + 2.0, egui::Stroke::new(1.0, bg));
    resp
}

pub(super) fn render_cover_section(
    app: &mut KrateApp,
    ui: &mut egui::Ui,
    dirty_color: egui::Color32,
) {
    if !app.settings.io.display_cover_art_in_tag_panel {
        return;
    }
    let s = app.strings();
    let has_selection = !app.ws.selected_ids.is_empty();
    let cover_dirty = app.ws.selected_ids.iter().any(|id| {
        app.ws
            .track_by_id(*id)
            .is_some_and(|t| t.cover_edit.is_dirty())
    });

    let summary = app.summarize_selected_cover();
    let ctx = ui.ctx().clone();
    let keep_aspect = app.settings.ui.cover_keep_aspect_ratio;
    let box_max = 118.0;
    let placeholder_size = 104.0;

    let mut ctx_action: Option<CoverCtxAction> = None;
    let has_cover_any = !matches!(summary, MultiCoverSummary::None | MultiCoverSummary::Empty);
    let is_mixed = matches!(summary, MultiCoverSummary::Mixed);
    let single_loaded_art = match &summary {
        MultiCoverSummary::SingleLoaded(arts) if !arts.is_empty() => Some((
            arts.clone(),
            app.covers.selected_idx.min(arts.len().saturating_sub(1)),
        )),
        _ => None,
    };
    let active_cover_idx = single_loaded_art.as_ref().map(|(_, i)| *i).unwrap_or(0);
    let menu_state = CoverMenuState {
        has_selection,
        has_cover_any,
        has_single_art: single_loaded_art.is_some(),
        is_mixed,
        cover_dirty,
        keep_aspect,
        active_cover_idx,
        active_kind: single_loaded_art
            .as_ref()
            .and_then(|(arts, i)| arts.get(*i))
            .map(|a| a.pic_type),
        active_desc: single_loaded_art
            .as_ref()
            .and_then(|(arts, i)| arts.get(*i))
            .map(|a| a.description.clone())
            .unwrap_or_default(),
    };

    let box_resp = ui.horizontal_top(|ui| {
        match &summary {
            MultiCoverSummary::SingleLoaded(arts) if !arts.is_empty() => {
                if app.covers.selected_idx >= arts.len() {
                    app.covers.selected_idx = 0;
                }
                let cover_idx = app.covers.selected_idx;
                let art = &arts[cover_idx];
                if let Some(tex_id) = ensure_cover_texture(app, &ctx, art) {
                    let img_size = aspect_cover_size(art, box_max, keep_aspect, 24.0);
                    let img_resp = ui
                        .add(
                            egui::Image::new((tex_id, img_size))
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text("Click to zoom; right-click for cover menu");
                    if img_resp.clicked() {
                        app.dialogs.cover_zoom_open = true;
                    }
                    img_resp.context_menu(|ui| {
                        render_cover_context_menu(ui, s, &menu_state, &mut ctx_action);
                    });
                } else {
                    let r = paint_disc_placeholder(ui, placeholder_size);
                    r.context_menu(|ui| {
                        render_cover_context_menu(ui, s, &menu_state, &mut ctx_action);
                    });
                }

                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(&art.mime_type).small());
                    let dims = match (art.width, art.height) {
                        (Some(w), Some(h)) => format!("{w}x{h}"),
                        _ => s.editor_cover_unknown_dims.to_string(),
                    };
                    ui.label(egui::RichText::new(dims).small());
                    ui.label(egui::RichText::new(format!("{} KB", art.size_kb())).small());
                    ui.label(egui::RichText::new(art.pic_type.label()).small());
                    if !art.description.trim().is_empty() {
                        ui.label(
                            egui::RichText::new(&art.description)
                                .small()
                                .italics()
                                .color(ui.visuals().weak_text_color()),
                        );
                    }
                    if arts.len() > 1 {
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            if ui.small_button("<").clicked() {
                                app.covers.selected_idx = if cover_idx == 0 {
                                    arts.len() - 1
                                } else {
                                    cover_idx - 1
                                };
                                app.covers.zoom_texture = None;
                            }
                            ui.label(
                                egui::RichText::new(format!("{}/{}", cover_idx + 1, arts.len()))
                                    .small(),
                            );
                            if ui.small_button(">").clicked() {
                                app.covers.selected_idx = (cover_idx + 1) % arts.len();
                                app.covers.zoom_texture = None;
                            }
                        });
                    }
                });
            }
            MultiCoverSummary::SingleOnDisk => {
                let r = paint_disc_placeholder(ui, placeholder_size);
                r.context_menu(|ui| {
                    render_cover_context_menu(ui, s, &menu_state, &mut ctx_action);
                });
                ui.label(
                    egui::RichText::new(s.editor_cover_loading)
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }
            MultiCoverSummary::Mixed => {
                let r = paint_disc_placeholder(ui, placeholder_size);
                r.context_menu(|ui| {
                    render_cover_context_menu(ui, s, &menu_state, &mut ctx_action);
                });
                ui.label(
                    egui::RichText::new("Cover varies")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }
            MultiCoverSummary::SingleLoaded(_)
            | MultiCoverSummary::None
            | MultiCoverSummary::Empty => {
                let r = paint_disc_placeholder(ui, placeholder_size);
                r.context_menu(|ui| {
                    render_cover_context_menu(ui, s, &menu_state, &mut ctx_action);
                });
            }
        }
    });
    app.covers.drop_rect = Some(box_resp.response.rect);

    if let Some(act) = ctx_action {
        dispatch_cover_ctx_action(app, act, &menu_state);
    }

    if let Some((idx, mut draft)) = app.dialogs.cover_desc_dialog.take() {
        match show_cover_description_modal(&ctx, "editor_cover_desc_modal", s, &mut draft) {
            Some(true) => app.set_selected_cover_description(idx, draft.trim().to_string()),
            Some(false) => {}
            None => app.dialogs.cover_desc_dialog = Some((idx, draft)),
        }
    }

    if app.dialogs.cover_zoom_open {
        if let Some((arts, cover_idx)) = &single_loaded_art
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
            } else {
                tracing::warn!(mime = %art.mime_type, bytes = art.data.len(), "Failed to decode cover zoom texture");
                app.dialogs.cover_zoom_open = false;
                app.status_message = "Failed to decode cover image preview.".to_string();
            }
        } else {
            app.dialogs.cover_zoom_open = false;
        }
    }

    if cover_dirty {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            draw_inline_icon(ui, IconKind::DirtyDot, 10.0, dirty_color);
            ui.label(
                egui::RichText::new(s.editor_cover_dirty)
                    .small()
                    .color(dirty_color),
            );
            if small_icon_button(ui, IconKind::Revert, true)
                .on_hover_text(s.editor_cover_revert)
                .clicked()
            {
                app.revert_selected_covers();
            }
        });
    }
}
