use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Weak};

use eframe::egui;

use crate::core::cover_cache::CoverCache;
use crate::core::cover_ops::{cover_content_key, decode_cover_thumbnail};
use crate::core::i18n::Strings;
use crate::core::model::{CoverArt, DecodedThumb, MultiCoverSummary, TrackSnapshot};
use crate::ui::dialogs::{dialog_footer, dialog_window};

#[derive(Default)]
pub struct CoverUiState {
    pub cache: CoverCache,
    pub covers_rev: u64,
    pub cached_summary: Option<MultiCoverSummary>,
    pub pending_history: Option<(String, Vec<TrackSnapshot>)>,
    pub thumb_cache: CoverThumbCache,
    pub zoom_texture: Option<(u64, usize, egui::TextureHandle)>,
    pub selected_idx: usize,
    pub drop_rect: Option<egui::Rect>,
}

impl CoverUiState {
    pub fn clear_for_scan(&mut self) {
        self.cache.clear();
        self.covers_rev = self.covers_rev.wrapping_add(1);
        self.thumb_cache.clear();
        self.zoom_texture = None;
        self.cached_summary = None;
    }

    pub fn invalidate_selection(&mut self) {
        self.zoom_texture = None;
        self.cached_summary = None;
    }
}

const COVER_THUMB_LRU_CAP: usize = 24;
const PREDECODED_THUMB_CAP: usize = 12;

/// Content-keyed LRU cache for editor cover preview GPU textures and worker-decoded thumbnails.
#[derive(Default)]
pub struct CoverThumbCache {
    textures: Vec<((usize, u64), egui::TextureHandle)>,
    predecoded: VecDeque<DecodedThumb>,
    arc_keys: Vec<(Weak<Vec<u8>>, (usize, u64))>,
}

impl CoverThumbCache {
    pub fn clear(&mut self) {
        self.textures.clear();
        self.predecoded.clear();
        self.arc_keys.clear();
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

    /// O(1)-amortized texture lookup/upload for `Arc<Vec<u8>>` cover buffers, avoiding
    /// re-hashing megabytes of image bytes on every UI frame.
    pub fn get_or_upload_arc(
        &mut self,
        ctx: &egui::Context,
        data: &Arc<Vec<u8>>,
    ) -> Option<egui::TextureId> {
        self.arc_keys.retain(|(w, _)| w.strong_count() > 0);
        let key = if let Some((_, cached_key)) = self
            .arc_keys
            .iter()
            .find(|(w, _)| w.upgrade().is_some_and(|arc| Arc::ptr_eq(&arc, data)))
        {
            *cached_key
        } else {
            let computed = cover_content_key(data);
            if self.arc_keys.len() >= 64 {
                self.arc_keys.remove(0);
            }
            self.arc_keys.push((Arc::downgrade(data), computed));
            computed
        };
        self.get_or_upload_with_key(ctx, data, key)
    }

    pub fn get_or_upload(
        &mut self,
        ctx: &egui::Context,
        bytes: &[u8],
    ) -> Option<egui::TextureId> {
        let key = cover_content_key(bytes);
        self.get_or_upload_with_key(ctx, bytes, key)
    }

    fn get_or_upload_with_key(
        &mut self,
        ctx: &egui::Context,
        bytes: &[u8],
        key: (usize, u64),
    ) -> Option<egui::TextureId> {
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

/// Computes display dimensions for a cover thumbnail/preview, optionally preserving aspect ratio.
pub fn aspect_cover_size(
    art: &CoverArt,
    max_dim: f32,
    keep_aspect: bool,
    min_side: f32,
) -> egui::Vec2 {
    if !keep_aspect {
        return egui::vec2(max_dim, max_dim);
    }
    match (art.width, art.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => {
            let wf = w as f32;
            let hf = h as f32;
            if wf >= hf {
                egui::vec2(max_dim, (max_dim * (hf / wf)).max(min_side))
            } else {
                egui::vec2((max_dim * (wf / hf)).max(min_side), max_dim)
            }
        }
        _ => egui::vec2(max_dim, max_dim),
    }
}

/// Renders a modal window to edit a cover image's description.
/// Returns `Some(true)` on OK/Enter, `Some(false)` on Cancel/close, or `None` while still open.
pub fn show_cover_description_modal(
    ctx: &egui::Context,
    id_salt: &str,
    s: &Strings,
    draft: &mut String,
) -> Option<bool> {
    let mut open = true;
    let mut ok_clicked = false;
    let mut cancel_clicked = false;
    dialog_window(
        ctx,
        id_salt,
        "Set Cover Description",
        &mut open,
        [360.0, 130.0],
        [280.0, 120.0],
    )
    .show(ctx, |ui| {
        ui.label("Description:");
        let te = ui.add(egui::TextEdit::singleline(draft).desired_width(f32::INFINITY));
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
        Some(true)
    } else if cancel_clicked || !open {
        Some(false)
    } else {
        None
    }
}

