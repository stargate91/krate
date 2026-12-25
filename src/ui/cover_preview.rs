use std::collections::{HashMap, VecDeque};

use eframe::egui;

use crate::core::model::{CoverArt, DecodedThumb, cover_content_key, decode_cover_thumbnail};

const COVER_THUMB_LRU_CAP: usize = 24;
const PREDECODED_THUMB_CAP: usize = 12;

/// Content-keyed LRU cache for editor cover preview GPU textures and worker-decoded thumbnails.
#[derive(Default)]
pub struct CoverThumbCache {
    textures: Vec<((usize, u64), egui::TextureHandle)>,
    predecoded: VecDeque<DecodedThumb>,
}

impl CoverThumbCache {
    pub fn clear(&mut self) {
        self.textures.clear();
        self.predecoded.clear();
    }

    pub fn push_predecoded(&mut self, thumb: DecodedThumb) {
        if self.textures.iter().any(|(k, _)| *k == thumb.key)
            || self.predecoded.iter().any(|t| t.key == thumb.key)
        {
            return;
        }
        if self.predecoded.len() >= PREDECODED_THUMB_CAP {
            self.predecoded.pop_front();
        }
        self.predecoded.push_back(thumb);
    }

    pub fn get_or_upload(
        &mut self,
        ctx: &egui::Context,
        bytes: &[u8],
    ) -> Option<egui::TextureId> {
        let key = cover_content_key(bytes);
        if let Some(pos) = self.textures.iter().position(|(k, _)| *k == key) {
            if pos + 1 < self.textures.len() {
                let entry = self.textures.remove(pos);
                self.textures.push(entry);
            }
            return self.textures.last().map(|(_, tex)| tex.id());
        }

        let thumb = if let Some(pos) = self.predecoded.iter().position(|t| t.key == key) {
            self.predecoded.remove(pos)?
        } else if let Some(t) = decode_cover_thumbnail(bytes, 360) {
            t
        } else {
            tracing::warn!(len = bytes.len(), "Failed decoding cover thumbnail for cache");
            return None;
        };

        let size = [thumb.width as usize, thumb.height as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &thumb.rgba);
        let tex = ctx.load_texture(
            format!("cover_preview_{}_{}", key.0, key.1),
            color_image,
            egui::TextureOptions::LINEAR,
        );
        let tex_id = tex.id();
        if self.textures.len() >= COVER_THUMB_LRU_CAP {
            let _ = self.textures.remove(0);
        }
        self.textures.push((key, tex));
        Some(tex_id)
    }
}

pub fn load_cover_texture_from_bytes(
    ctx: &egui::Context,
    tex_name: impl Into<String>,
    bytes: &[u8],
    max_thumb_dim: Option<u32>,
) -> Option<egui::TextureHandle> {
    let img = match image::load_from_memory(bytes) {
        Ok(i) => i,
        Err(e) => {
            tracing::warn!(len = bytes.len(), error = %e, "Failed decoding cover bytes for texture preview");
            return None;
        }
    };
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

