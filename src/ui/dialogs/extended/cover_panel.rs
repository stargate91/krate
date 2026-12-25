use eframe::egui;

use crate::core::cover_ops::load_cover_from_image_file_typed;
use crate::core::platform::paste_cover_from_clipboard;
use crate::core::model::CoverKind;
use crate::ui::cover_preview::ensure_cached_thumbnail_texture;

use super::ExtendedTagsDialogState;

pub(super) fn render_extended_cover_panel(
    state: &mut ExtendedTagsDialogState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
) {
    ui.strong("Cover Art");
    if state.covers_keep {
        ui.label(
            egui::RichText::new("<keep> (covers differ across selected files)")
                .small()
                .color(egui::Color32::from_rgb(230, 180, 90)),
        );
    }

    let cov_len = state.covers.len();
    if state.cover_idx >= cov_len && cov_len > 0 {
        state.cover_idx = cov_len - 1;
    }
    if cov_len > 0 {
        let c_idx = state.cover_idx;
        let art = &mut state.covers[c_idx];
        let tex_key = format!("ext_cov_{c_idx}_{}", art.data.len());
        let tex_id = ensure_cached_thumbnail_texture(
            ctx,
            &mut state.cover_textures,
            &tex_key,
            &art.data,
            220,
        );
        ui.image((tex_id, egui::vec2(170.0, 170.0)));

        let dims = match (art.width, art.height) {
            (Some(w), Some(h)) => format!("{w}x{h}"),
            _ => "?".to_string(),
        };
        ui.label(
            egui::RichText::new(format!(
                "{}/{} — {} | {dims} | {} KB",
                c_idx + 1,
                cov_len,
                art.mime_type,
                art.size_kb()
            ))
            .small(),
        );
        ui.horizontal(|ui| {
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
                state.covers_dirty = true;
                state.covers_keep = false;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Desc:");
            if ui
                .add(egui::TextEdit::singleline(&mut art.description).desired_width(160.0))
                .changed()
            {
                state.covers_dirty = true;
                state.covers_keep = false;
            }
        });
    } else {
        ui.label(
            egui::RichText::new("No embedded cover art.").color(ui.visuals().weak_text_color()),
        );
    }

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(cov_len > 1, egui::Button::new("<")).clicked() {
            state.cover_idx = if state.cover_idx == 0 {
                cov_len - 1
            } else {
                state.cover_idx - 1
            };
        }
        if ui.add_enabled(cov_len > 1, egui::Button::new(">")).clicked() {
            state.cover_idx = (state.cover_idx + 1) % cov_len;
        }
        if ui.small_button("Add...").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("Images", &["jpg", "jpeg", "png", "webp"])
                .pick_file()
        {
            match load_cover_from_image_file_typed(&path, CoverKind::Front) {
                Ok(art) => {
                    state.covers.push(art);
                    state.cover_idx = state.covers.len() - 1;
                    state.covers_dirty = true;
                    state.covers_keep = false;
                    state.cover_textures.clear();
                    state.error = None;
                }
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "Failed adding cover in Extended Tags");
                    state.error = Some(e);
                }
            }
        }
        if ui
            .add_enabled(cov_len > 0, egui::Button::new("Replace...").small())
            .clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("Images", &["jpg", "jpeg", "png", "webp"])
                .pick_file()
        {
            match load_cover_from_image_file_typed(&path, CoverKind::Front) {
                Ok(art) => {
                    let idx = state.cover_idx;
                    state.covers[idx] = art;
                    state.covers_dirty = true;
                    state.covers_keep = false;
                    state.cover_textures.clear();
                    state.error = None;
                }
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "Failed replacing cover in Extended Tags");
                    state.error = Some(e);
                }
            }
        }
        if ui.small_button("Paste").clicked() {
            match paste_cover_from_clipboard(CoverKind::Front) {
                Ok(art) => {
                    state.covers.push(art);
                    state.cover_idx = state.covers.len() - 1;
                    state.covers_dirty = true;
                    state.covers_keep = false;
                    state.cover_textures.clear();
                    state.error = None;
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Failed pasting cover in Extended Tags");
                    state.error = Some(e);
                }
            }
        }
        if ui
            .add_enabled(cov_len > 0, egui::Button::new("Remove").small())
            .clicked()
        {
            let idx = state.cover_idx;
            state.covers.remove(idx);
            state.cover_idx = state.cover_idx.min(state.covers.len().saturating_sub(1));
            state.covers_dirty = true;
            state.covers_keep = false;
            state.cover_textures.clear();
        }
        if ui
            .add_enabled(cov_len > 0, egui::Button::new("Export...").small())
            .clicked()
        {
            let art = &state.covers[state.cover_idx];
            let ext = match art.mime_type.as_str() {
                "image/png" => "png",
                "image/webp" => "webp",
                _ => "jpg",
            };
            if let Some(dest) = rfd::FileDialog::new()
                .set_file_name(format!("cover.{ext}"))
                .save_file()
            {
                match std::fs::write(&dest, art.data.as_ref()) {
                    Ok(()) => {
                        state.error = None;
                    }
                    Err(e) => {
                        tracing::warn!(path = %dest.display(), error = %e, "Failed exporting cover from Extended Tags");
                        state.error = Some(format!("Failed saving cover: {e}"));
                    }
                }
            }
        }
    });
    if let Some(err) = &state.error {
        ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
    }
}

