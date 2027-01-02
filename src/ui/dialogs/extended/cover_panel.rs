use eframe::egui;

use crate::core::model::CoverKind;
use crate::ui::cover_preview::ensure_cached_thumbnail_texture;
use crate::ui::icons::{IconKind, small_icon_button};

use super::ExtendedTagsDialogState;

pub(super) enum ExtendedCoverAction {
    AddFromDialog,
    ReplaceFromDialog,
    PasteFromClipboard,
    ExportToDialog,
}

pub(super) fn render_extended_cover_panel(
    state: &mut ExtendedTagsDialogState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
) -> Option<ExtendedCoverAction> {
    let mut action = None;
    let tokens = rack_ui::theme_tokens(ctx);
    let cov_len = state.covers.len();
    if state.cover_idx >= cov_len && cov_len > 0 {
        state.cover_idx = cov_len - 1;
    }

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;

        // Clean square cover thumbnail box
        let thumb_size = 152.0;
        ui.vertical(|ui| {
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(thumb_size, thumb_size), egui::Sense::click());
            let bg = ui.visuals().extreme_bg_color;
            ui.painter().rect(
                rect,
                2.0,
                bg,
                egui::Stroke::new(1.0, tokens.border_subtle),
                egui::StrokeKind::Inside,
            );

            if cov_len > 0 {
                let c_idx = state.cover_idx;
                let art = &state.covers[c_idx];
                let tex_key = format!("ext_cov_{c_idx}_{}", art.data.len());
                let tex_id = ensure_cached_thumbnail_texture(
                    ctx,
                    &mut state.cover_textures,
                    &tex_key,
                    &art.data,
                    240,
                );
                egui::Image::new((tex_id, rect.size()))
                    .fit_to_exact_size(rect.size() - egui::vec2(2.0, 2.0))
                    .paint_at(ui, rect.shrink(1.0));
            } else {
                // Minimal subtle disc placeholder (Mp3tag style)
                let center = rect.center();
                let disc_col = ui.visuals().weak_text_color().gamma_multiply(0.32);
                ui.painter().circle_filled(center, 30.0, disc_col);
                ui.painter().circle_filled(center, 11.0, bg);
                ui.painter().circle_stroke(
                    center,
                    11.0,
                    egui::Stroke::new(1.0, disc_col),
                );
                ui.painter().circle_filled(center, 4.5, disc_col);
            }

            // Secondary actions & metadata stay out of the main layout in the context menu
            let mut remove_cover = false;
            resp.context_menu(|ui| {
                ui.set_min_width(170.0);
                if ui.button("Add cover...").clicked() {
                    action = Some(ExtendedCoverAction::AddFromDialog);
                    ui.close();
                }
                if ui
                    .add_enabled(cov_len > 0, egui::Button::new("Replace cover..."))
                    .clicked()
                {
                    action = Some(ExtendedCoverAction::ReplaceFromDialog);
                    ui.close();
                }
                if ui.button("Paste cover").clicked() {
                    action = Some(ExtendedCoverAction::PasteFromClipboard);
                    ui.close();
                }
                if ui
                    .add_enabled(cov_len > 0, egui::Button::new("Save cover..."))
                    .clicked()
                {
                    action = Some(ExtendedCoverAction::ExportToDialog);
                    ui.close();
                }
                if ui
                    .add_enabled(cov_len > 0, egui::Button::new("Remove cover"))
                    .clicked()
                {
                    remove_cover = true;
                    ui.close();
                }
                if cov_len > 0 {
                    ui.separator();
                    let art = &mut state.covers[state.cover_idx];
                    ui.menu_button("Cover Type", |ui| {
                        for k in CoverKind::ALL {
                            if ui.selectable_value(&mut art.pic_type, k, k.label()).changed() {
                                state.covers_dirty = true;
                                state.covers_keep = false;
                                ui.close();
                            }
                        }
                    });
                    ui.label(egui::RichText::new("Description").small());
                    if ui
                        .add(egui::TextEdit::singleline(&mut art.description).desired_width(160.0))
                        .changed()
                    {
                        state.covers_dirty = true;
                        state.covers_keep = false;
                    }
                }
            });
            if remove_cover {
                let idx = state.cover_idx;
                state.covers.remove(idx);
                state.cover_idx = state.cover_idx.min(state.covers.len().saturating_sub(1));
                state.covers_dirty = true;
                state.covers_keep = false;
                state.cover_textures.clear();
            }

            if state.covers_keep {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("<keep>")
                        .small()
                        .italics()
                        .color(tokens.warn),
                );
            } else if cov_len > 0 {
                let art = &state.covers[state.cover_idx];
                let dims = match (art.width, art.height) {
                    (Some(w), Some(h)) => format!("{w}×{h}"),
                    _ => "?".to_string(),
                };
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("{dims} • {} KB", art.size_kb()))
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }

            if cov_len > 1 {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    if ui.small_button("<").clicked() {
                        state.cover_idx = if state.cover_idx == 0 {
                            cov_len - 1
                        } else {
                            state.cover_idx - 1
                        };
                    }
                    ui.label(
                        egui::RichText::new(format!("{}/{}", state.cover_idx + 1, cov_len))
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    );
                    if ui.small_button(">").clicked() {
                        state.cover_idx = (state.cover_idx + 1) % cov_len;
                    }
                });
            }
        });

        // Vertical strip of 3 compact icon buttons (Add / Save / Remove)
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if small_icon_button(ui, IconKind::Plus, true)
                .on_hover_text("Add cover...")
                .clicked()
            {
                action = Some(ExtendedCoverAction::AddFromDialog);
            }
            if small_icon_button(ui, IconKind::Save, cov_len > 0)
                .on_hover_text("Save cover...")
                .clicked()
            {
                action = Some(ExtendedCoverAction::ExportToDialog);
            }
            if small_icon_button(ui, IconKind::Clear, cov_len > 0)
                .on_hover_text("Remove cover")
                .clicked()
            {
                let idx = state.cover_idx;
                state.covers.remove(idx);
                state.cover_idx = state.cover_idx.min(state.covers.len().saturating_sub(1));
                state.covers_dirty = true;
                state.covers_keep = false;
                state.cover_textures.clear();
            }
        });
    });

    if let Some(err) = &state.error {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(err).small().color(tokens.danger));
    }

    action
}
