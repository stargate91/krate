use std::path::PathBuf;

use crate::core::cover_ops::load_cover_from_image_file_typed;
use crate::core::model::{CoverArt, CoverKind};
use crate::ui::KrateApp;
use crate::worker::CoverModifyOp;

const COVER_IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif"];

fn cover_file_ext(mime_type: &str) -> &'static str {
    match mime_type {
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    }
}

pub(in crate::ui) fn pick_cover_image_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Images", COVER_IMAGE_EXTS)
        .pick_file()
}

pub(in crate::ui) fn save_cover_to_dialog(
    art: &CoverArt,
    default_stem: &str,
) -> Option<Result<String, String>> {
    let ext = cover_file_ext(&art.mime_type);
    let save_path = rfd::FileDialog::new()
        .set_file_name(format!("{default_stem}.{ext}"))
        .save_file()?;
    Some(
        std::fs::write(&save_path, art.data.as_ref())
            .map(|()| save_path.display().to_string())
            .map_err(|e| e.to_string()),
    )
}

impl KrateApp {
    pub fn replace_selected_cover_from_dialog(&mut self, append: bool) {
        if self.ws.selected_ids.is_empty() {
            return;
        }
        if let Some(img_path) = pick_cover_image_dialog() {
            self.apply_cover_from_image_path(&img_path, CoverKind::Front, append);
        }
    }

    pub fn replace_active_cover_slot_from_dialog(&mut self, cover_idx: usize) {
        if self.ws.selected_ids.is_empty() {
            return;
        }
        if let Some(img_path) = pick_cover_image_dialog() {
            match load_cover_from_image_file_typed(&img_path, CoverKind::Front) {
                Ok(art) => {
                    let label = self.strings().hist_cover_replace;
                    self.modify_selected_covers(
                        CoverModifyOp::ReplaceAt { cover_idx, art },
                        label,
                        false,
                        true,
                    );
                }
                Err(err) => {
                    self.status_message = err;
                }
            }
        }
    }

    pub(in crate::ui) fn resolve_track_covers_res(
        &self,
        track_id: u64,
    ) -> Result<Vec<CoverArt>, String> {
        if let Some(cached) = self.track_effective_covers(track_id) {
            return Ok(cached);
        }
        let tr = self
            .ws
            .track_by_id(track_id)
            .ok_or_else(|| format!("Track ID {track_id} not found."))?;
        crate::core::io::read_covers_from_disk(&tr.path).map_err(|e| {
            tracing::warn!(path = %tr.path.display(), error = %e, "Failed reading disk covers");
            e
        })
    }

    pub fn export_selected_cover(&mut self) {
        let s = self.strings();
        let Some(first_id) = self.ws.selected_ids.iter().next().copied() else {
            return;
        };
        let covers = match self.resolve_track_covers_res(first_id) {
            Ok(c) => c,
            Err(e) => {
                self.status_message = format!("Failed reading cover to export: {e}");
                return;
            }
        };
        let Some(art) = covers
            .get(self.covers.selected_idx)
            .or_else(|| covers.first())
            .cloned()
        else {
            self.status_message = s.cover_none_to_export.to_string();
            return;
        };
        if let Some(res) = save_cover_to_dialog(&art, "cover") {
            match res {
                Ok(display) => {
                    self.status_message = format!("{} {display}", s.cover_saved_prefix);
                }
                Err(e) => {
                    self.status_message = format!("{} {e}", s.cover_export_err_prefix);
                }
            }
        }
    }
}

