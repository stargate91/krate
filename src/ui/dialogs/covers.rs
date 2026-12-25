use eframe::egui;

use crate::core::cover_ops::{load_cover_from_image_file_typed, paste_cover_from_clipboard};
use crate::core::model::{CoverArt, CoverEdit, CoverKind};
use crate::ui::icons::{IconKind, small_icon_button};
use std::collections::HashMap;
use crate::ui::{ActiveDialog, KrateApp};

#[derive(Default)]
pub struct ManageCoversDialogState {
    pub list: Vec<CoverArt>,
    pub merge: bool,
    pub textures: HashMap<String, egui::TextureHandle>,
}

pub fn show_manage_covers_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    egui::Window::new("Manage Embedded Covers")
        .open(&mut open)
        .default_width(640.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Editing covers for {} selected track(s):",
                        app.selected_ids.len()
                    ))
                    .small()
                    .color(ui.visuals().weak_text_color()),
                );
                ui.radio_value(
                    &mut app.dialogs.covers.merge,
                    false,
                    "Replace all covers on selected",
                );
                ui.radio_value(
                    &mut app.dialogs.covers.merge,
                    true,
                    "Append / Merge onto each track",
                );
            });
            ui.separator();

            let len = app.dialogs.covers.list.len();
            let mut swap_pair: Option<(usize, usize)> = None;
            let mut remove_idx: Option<usize> = None;
            let mut export_idx: Option<usize> = None;

            egui::ScrollArea::vertical()
                .id_salt("manage_covers_scroll")
                .max_height(320.0)
                .show(ui, |ui| {
                    if len == 0 {
                        ui.label("No covers in list.");
                    }
                    for idx in 0..len {
                        let art = &mut app.dialogs.covers.list[idx];
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Thumbnail texture cached per index+len
                                let tex_key = format!("mc_{idx}_{}", art.data.len());
                                let tex_id = app
                                    .dialogs
                                    .covers.textures
                                    .entry(tex_key.clone())
                                    .or_insert_with(|| {
                                        let img = image::load_from_memory(&art.data)
                                            .map(|i| i.thumbnail(64, 64).to_rgba8())
                                            .unwrap_or_else(|_| image::RgbaImage::new(1, 1));
                                        let sz = [img.width() as usize, img.height() as usize];
                                        let cimg = egui::ColorImage::from_rgba_unmultiplied(
                                            sz,
                                            &img.into_raw(),
                                        );
                                        ctx.load_texture(
                                            tex_key,
                                            cimg,
                                            egui::TextureOptions::LINEAR,
                                        )
                                    })
                                    .id();
                                ui.image((tex_id, egui::vec2(56.0, 56.0)));

                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(format!("#{}", idx + 1));
                                        egui::ComboBox::from_id_salt(("mc_kind", idx))
                                            .width(130.0)
                                            .selected_text(art.pic_type.label())
                                            .show_ui(ui, |ui| {
                                                for k in CoverKind::ALL {
                                                    ui.selectable_value(
                                                        &mut art.pic_type,
                                                        k,
                                                        k.label(),
                                                    );
                                                }
                                            });
                                        let dims = match (art.width, art.height) {
                                            (Some(w), Some(h)) => format!("{w}x{h}"),
                                            _ => "?".to_string(),
                                        };
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} | {dims} | {} KB",
                                                art.mime_type,
                                                art.size_kb()
                                            ))
                                            .small()
                                            .color(ui.visuals().weak_text_color()),
                                        );
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Description:");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut art.description)
                                                .desired_width(240.0)
                                                .hint_text("Optional cover description"),
                                        );
                                    });
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if small_icon_button(ui, IconKind::Clear, true)
                                            .on_hover_text("Remove")
                                            .clicked()
                                        {
                                            remove_idx = Some(idx);
                                        }
                                        if ui.small_button("Save").clicked() {
                                            export_idx = Some(idx);
                                        }
                                        if small_icon_button(
                                            ui,
                                            IconKind::ArrowDown,
                                            idx + 1 < len,
                                        )
                                        .clicked()
                                        {
                                            swap_pair = Some((idx, idx + 1));
                                        }
                                        if small_icon_button(ui, IconKind::ArrowUp, idx > 0).clicked()
                                        {
                                            swap_pair = Some((idx, idx - 1));
                                        }
                                    },
                                );
                            });
                        });
                    }
                });

            if let Some((a, b)) = swap_pair {
                app.dialogs.covers.list.swap(a, b);
                app.dialogs.covers.textures.clear();
            }
            if let Some(idx) = remove_idx {
                app.dialogs.covers.list.remove(idx);
                app.dialogs.covers.textures.clear();
            }
            if let Some(idx) = export_idx
                && let Some(art) = app.dialogs.covers.list.get(idx)
            {
                let ext = match art.mime_type.as_str() {
                    "image/png" => "png",
                    "image/webp" => "webp",
                    _ => "jpg",
                };
                if let Some(save_path) = rfd::FileDialog::new()
                    .set_file_name(format!("cover_{}.{ext}", idx + 1))
                    .save_file()
                {
                    let _ = std::fs::write(save_path, art.data.as_ref());
                }
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Add Image...").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Images", &["jpg", "jpeg", "png", "webp", "bmp", "gif"])
                        .pick_file()
                {
                    match load_cover_from_image_file_typed(&path, CoverKind::Front) {
                        Ok(art) => {
                            app.dialogs.covers.list.push(art);
                            app.dialogs.covers.textures.clear();
                        }
                        Err(e) => app.status_message = e,
                    }
                }
                if ui.button("Paste from Clipboard").clicked() {
                    match paste_cover_from_clipboard(CoverKind::Front) {
                        Ok(art) => {
                            app.dialogs.covers.list.push(art);
                            app.dialogs.covers.textures.clear();
                        }
                        Err(e) => app.status_message = e,
                    }
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(s.btn_apply).clicked() {
                    should_apply = true;
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if should_apply {
        let covers: Vec<CoverArt> = std::mem::take(&mut app.dialogs.covers.list);
        let merge_mode = app.dialogs.covers.merge;
        let ids: Vec<u64> = app.selected_ids.iter().copied().collect();
        let before = app.capture_snapshots(&ids);
        for &id in &ids {
            let existing = if merge_mode {
                app.track_effective_covers(id).unwrap_or_else(|| {
                    app.track_index_by_id
                        .get(&id)
                        .and_then(|&i| crate::core::io::read_covers_from_disk(&app.tracks[i].path).ok())
                        .unwrap_or_default()
                })
            } else {
                Vec::new()
            };
            if let Some(&idx) = app.track_index_by_id.get(&id) {
                let mut combined = existing;
                for c in &covers {
                    if !combined.iter().any(|e| e.data == c.data && e.pic_type == c.pic_type) {
                        combined.push(c.clone());
                    }
                }
                app.tracks[idx].cover_edit = CoverEdit::Modified(combined);
            }
        }
        app.push_tag_history("Manage covers", before, None);
        app.selected_cover_idx = 0;
        app.cover_texture = None;
        app.dialogs.covers.textures.clear();
        app.editor_sync_needed = true;
        app.view_dirty = true;
        app.maybe_auto_save();
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.covers.textures.clear();
        app.dialogs.active = ActiveDialog::None;
    }
}

impl KrateApp {
    pub fn open_manage_covers_dialog(&mut self) {
        let Some(&first_id) = self.selected_ids.iter().next() else {
            return;
        };
        let list = self.track_effective_covers(first_id).unwrap_or_else(|| {
            self.track_index_by_id
                .get(&first_id)
                .and_then(|&i| crate::core::io::read_covers_from_disk(&self.tracks[i].path).ok())
                .unwrap_or_default()
        });
        self.dialogs.covers.list = list;
        self.dialogs.covers.textures.clear();
        self.dialogs.active = ActiveDialog::ManageCovers;
    }
}

