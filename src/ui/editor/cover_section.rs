use eframe::egui;

use crate::core::model::{CoverArt, CoverEdit, CoverKind, MultiCoverSummary};
use crate::ui::cover_preview::{load_cover_texture_from_bytes, show_cover_lightbox_window};
use crate::ui::dialogs::{BatchTab, dialog_footer, dialog_window};
use crate::ui::icons::{IconKind, draw_inline_icon, small_icon_button};
use crate::ui::{ActiveDialog, KrateApp};

enum CoverCtxAction {
    Add,
    Replace,
    Extract,
    Adjust,
    Cut,
    Copy,
    Paste,
    Remove,
    Revert,
    Manage,
    SetKind(usize, CoverKind),
    EditDescription(usize, String),
    ToggleAspectRatio,
}

fn ensure_cover_texture(
    app: &mut KrateApp,
    ctx: &egui::Context,
    art: &CoverArt,
) -> Option<egui::TextureId> {
    app.cover_thumb_cache.get_or_upload(ctx, &art.data)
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

fn aspect_cover_size(art: &CoverArt, max_dim: f32, keep_aspect: bool) -> egui::Vec2 {
    if !keep_aspect {
        return egui::vec2(max_dim, max_dim);
    }
    match (art.width, art.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => {
            let wf = w as f32;
            let hf = h as f32;
            if wf >= hf {
                egui::vec2(max_dim, (max_dim * (hf / wf)).max(24.0))
            } else {
                egui::vec2((max_dim * (wf / hf)).max(24.0), max_dim)
            }
        }
        _ => egui::vec2(max_dim, max_dim),
    }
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
    let s = app.strings();
    let has_selection = !app.ws.selected_ids.is_empty();
    let cover_dirty = app.ws.selected_ids.iter().any(|id| {
        app.ws
            .track_by_id(*id)
            .is_some_and(|t| t.cover_edit.is_dirty())
    });

    let summary = app.summarize_selected_cover();
    let ctx = ui.ctx().clone();
    let keep_aspect = app.settings.cover_keep_aspect_ratio;
    let box_max = 118.0;
    let placeholder_size = 104.0;

    let mut ctx_action: Option<CoverCtxAction> = None;
    let has_cover_any = !matches!(summary, MultiCoverSummary::None | MultiCoverSummary::Empty);
    let is_mixed = matches!(summary, MultiCoverSummary::Mixed);
    let single_loaded_art = match &summary {
        MultiCoverSummary::SingleLoaded(arts) if !arts.is_empty() => Some((
            arts.clone(),
            app.selected_cover_idx.min(arts.len().saturating_sub(1)),
        )),
        _ => None,
    };
    let active_cover_idx = single_loaded_art.as_ref().map(|(_, i)| *i).unwrap_or(0);
    let active_kind = single_loaded_art
        .as_ref()
        .and_then(|(arts, i)| arts.get(*i))
        .map(|a| a.pic_type);
    let active_desc = single_loaded_art
        .as_ref()
        .and_then(|(arts, i)| arts.get(*i))
        .map(|a| a.description.clone())
        .unwrap_or_default();

    let render_cover_ctx = |ui: &mut egui::Ui, ctx_action: &mut Option<CoverCtxAction>| {
        ui.set_min_width(210.0);
        if ui
            .add_enabled(
                has_selection,
                egui::Button::new("Add cover...\tCtrl+Alt+A"),
            )
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Add);
            ui.close();
        }
        if ui
            .add_enabled(has_cover_any, egui::Button::new("Remove cover"))
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Remove);
            ui.close();
        }
        if ui
            .add_enabled(has_cover_any, egui::Button::new("Replace cover..."))
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Replace);
            ui.close();
        }
        if ui
            .add_enabled(
                single_loaded_art.is_some(),
                egui::Button::new("Extract cover..."),
            )
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Extract);
            ui.close();
        }
        if ui
            .add_enabled(has_cover_any, egui::Button::new("Adjust cover..."))
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Adjust);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(
                has_selection,
                egui::Button::new("Manage covers...\tCtrl+Alt+M"),
            )
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Manage);
            ui.close();
        }
        ui.separator();
        ui.add_enabled_ui(has_cover_any, |ui| {
            ui.menu_button("Set cover type", |ui| {
                for kind in CoverKind::ALL {
                    if ui
                        .radio(active_kind == Some(kind), kind.label())
                        .clicked()
                    {
                        *ctx_action = Some(CoverCtxAction::SetKind(active_cover_idx, kind));
                        ui.close();
                    }
                }
            });
            if ui.button("Set cover description...").clicked() {
                *ctx_action =
                    Some(CoverCtxAction::EditDescription(active_cover_idx, active_desc.clone()));
                ui.close();
            }
        });
        ui.separator();
        if ui
            .add_enabled(single_loaded_art.is_some(), egui::Button::new("Cut cover"))
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Cut);
            ui.close();
        }
        if ui
            .add_enabled(single_loaded_art.is_some(), egui::Button::new("Copy cover"))
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Copy);
            ui.close();
        }
        if ui
            .add_enabled(has_selection, egui::Button::new("Paste cover"))
            .clicked()
        {
            *ctx_action = Some(CoverCtxAction::Paste);
            ui.close();
        }
        ui.separator();
        let mut aspect_chk = keep_aspect;
        if ui.checkbox(&mut aspect_chk, "Correct aspect ratio").changed() {
            *ctx_action = Some(CoverCtxAction::ToggleAspectRatio);
            ui.close();
        }
        if cover_dirty {
            ui.separator();
            if ui.button(s.editor_cover_revert).clicked() {
                *ctx_action = Some(CoverCtxAction::Revert);
                ui.close();
            }
        }
    };

    let box_resp = ui.horizontal_top(|ui| {
        match &summary {
            MultiCoverSummary::SingleLoaded(arts) if !arts.is_empty() => {
                if app.selected_cover_idx >= arts.len() {
                    app.selected_cover_idx = 0;
                }
                let cover_idx = app.selected_cover_idx;
                let art = &arts[cover_idx];
                if let Some(tex_id) = ensure_cover_texture(app, &ctx, art) {
                    let img_size = aspect_cover_size(art, box_max, keep_aspect);
                    let img_resp = ui
                        .add(
                            egui::Image::new((tex_id, img_size))
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text("Click to zoom; right-click for cover menu");
                    if img_resp.clicked() {
                        app.dialogs.cover_zoom_open = true;
                    }
                    img_resp.context_menu(|ui| render_cover_ctx(ui, &mut ctx_action));
                } else {
                    let r = paint_disc_placeholder(ui, placeholder_size);
                    r.context_menu(|ui| render_cover_ctx(ui, &mut ctx_action));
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
                                app.selected_cover_idx = if cover_idx == 0 {
                                    arts.len() - 1
                                } else {
                                    cover_idx - 1
                                };
                                app.cover_zoom_texture = None;
                            }
                            ui.label(
                                egui::RichText::new(format!("{}/{}", cover_idx + 1, arts.len()))
                                    .small(),
                            );
                            if ui.small_button(">").clicked() {
                                app.selected_cover_idx = (cover_idx + 1) % arts.len();
                                app.cover_zoom_texture = None;
                            }
                        });
                    }
                });
            }
            MultiCoverSummary::SingleOnDisk => {
                let r = paint_disc_placeholder(ui, placeholder_size);
                r.context_menu(|ui| render_cover_ctx(ui, &mut ctx_action));
                ui.label(
                    egui::RichText::new(s.editor_cover_loading)
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }
            MultiCoverSummary::Mixed => {
                let r = paint_disc_placeholder(ui, placeholder_size);
                r.context_menu(|ui| render_cover_ctx(ui, &mut ctx_action));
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
                r.context_menu(|ui| render_cover_ctx(ui, &mut ctx_action));
            }
        }
    });
    app.cover_drop_rect = Some(box_resp.response.rect);

    if let Some(act) = ctx_action {
        match act {
            CoverCtxAction::Add => app.replace_selected_cover_from_dialog(true),
            CoverCtxAction::Replace => {
                if is_mixed {
                    app.replace_selected_cover_from_dialog(false);
                } else {
                    app.replace_active_cover_slot_from_dialog(active_cover_idx);
                }
            }
            CoverCtxAction::Extract => app.export_selected_cover(),
            CoverCtxAction::Adjust => {
                app.dialogs.batch.tab = BatchTab::CoverActions;
                app.dialogs.active = ActiveDialog::QuickAction;
            }
            CoverCtxAction::Cut => app.cut_selected_cover(),
            CoverCtxAction::Copy => app.copy_selected_cover(),
            CoverCtxAction::Paste => app.paste_cover_to_selected(false),
            CoverCtxAction::Remove => {
                if is_mixed {
                    app.remove_all_covers_from_selected();
                } else {
                    app.remove_current_cover_from_selected();
                }
            }
            CoverCtxAction::Revert => revert_selected_covers(app),
            CoverCtxAction::Manage => app.open_manage_covers_dialog(),
            CoverCtxAction::SetKind(idx, kind) => app.set_selected_cover_kind(idx, kind),
            CoverCtxAction::EditDescription(idx, cur) => {
                app.dialogs.cover_desc_dialog = Some((idx, cur));
            }
            CoverCtxAction::ToggleAspectRatio => {
                app.settings.cover_keep_aspect_ratio = !app.settings.cover_keep_aspect_ratio;
                app.ui_rev = app.ui_rev.wrapping_add(1);
            }
        }
    }

    if let Some((idx, mut draft)) = app.dialogs.cover_desc_dialog.take() {
        let mut desc_open = true;
        let mut ok_clicked = false;
        let mut cancel_clicked = false;
        dialog_window(
            &ctx,
            "editor_cover_desc_modal",
            "Set Cover Description",
            &mut desc_open,
            [360.0, 130.0],
            [280.0, 120.0],
        )
        .show(&ctx, |ui| {
            ui.label("Description:");
            let te = ui.add(egui::TextEdit::singleline(&mut draft).desired_width(f32::INFINITY));
            if te.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                ok_clicked = true;
            }
            ui.add_space(8.0);
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    cancel_clicked = true;
                }
                if ui.button(s.btn_ok).clicked() {
                    ok_clicked = true;
                }
            });
        });
        if ok_clicked {
            app.set_selected_cover_description(idx, draft.trim().to_string());
        } else if !cancel_clicked && desc_open {
            app.dialogs.cover_desc_dialog = Some((idx, draft));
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
                revert_selected_covers(app);
            }
        });
    }
}

fn revert_selected_covers(app: &mut KrateApp) {
    let s = app.strings();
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
    app.cover_zoom_texture = None;
    app.cached_cover_summary = None;
    app.ws.view_dirty = true;
}
