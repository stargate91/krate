use std::collections::HashMap;

use eframe::egui;

use crate::core::model::CoverArt;

pub fn load_cover_texture_from_bytes(
    ctx: &egui::Context,
    tex_name: impl Into<String>,
    bytes: &[u8],
    max_thumb_dim: Option<u32>,
) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = match max_thumb_dim {
        Some(dim) => img.thumbnail(dim, dim).to_rgba8(),
        None => img.to_rgba8(),
    };
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw());
    Some(ctx.load_texture(tex_name, color_image, egui::TextureOptions::LINEAR))
}

pub fn ensure_cached_thumbnail_texture(
    ctx: &egui::Context,
    cache: &mut HashMap<String, egui::TextureHandle>,
    tex_key: &str,
    bytes: &[u8],
    max_thumb_dim: u32,
) -> egui::TextureId {
    cache
        .entry(tex_key.to_string())
        .or_insert_with(|| {
            load_cover_texture_from_bytes(ctx, tex_key, bytes, Some(max_thumb_dim)).unwrap_or_else(
                || {
                    let cimg = egui::ColorImage::from_rgba_unmultiplied([1, 1], &[0, 0, 0, 0]);
                    ctx.load_texture(tex_key, cimg, egui::TextureOptions::LINEAR)
                },
            )
        })
        .id()
}

pub fn show_cover_lightbox_window(
    ctx: &egui::Context,
    title: &str,
    tex_id: egui::TextureId,
    art: &CoverArt,
    max_side: f32,
    open: &mut bool,
) {
    let mut win_open = *open;
    egui::Window::new(title)
        .open(&mut win_open)
        .collapsible(false)
        .resizable(true)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            let w = art.width.unwrap_or(500) as f32;
            let h = art.height.unwrap_or(500) as f32;
            let scale = (max_side / w.max(h)).min(1.0);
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
    if !win_open {
        *open = false;
    }
}

