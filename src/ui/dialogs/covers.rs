use std::collections::HashMap;

use eframe::egui;

use crate::core::cover_ops::load_cover_from_image_file_typed;
use crate::core::platform::paste_cover_from_clipboard;
use crate::core::model::{CoverArt, CoverKind};
use crate::ui::cover_preview::ensure_cached_thumbnail_texture;
use crate::ui::dialogs::{dialog_footer, dialog_window};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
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

    dialog_window(
        ctx,
        "manage_covers_v2",
        "Manage Embedded Covers",
        &mut open,
        [660.0, 460.0],
        [520.0, 320.0],
    )
    .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Editing covers for {} selected track(s):",
                        app.ws.selected_ids.len()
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

            let list_w = ui.available_width();
            let list_h = (ui.available_height() - 80.0).max(200.0);
            ui.allocate_ui_with_layout(
                egui::vec2(list_w, list_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let iw = ui.available_width();
                        let ih = ui.available_height().max(180.0);
                        ui.set_min_size(egui::vec2(iw, ih));
                        krate_scroll_vertical_fill(ui, "manage_covers_scroll", ih, |ui| {
                            if len == 0 {
                                ui.label(
                                    egui::RichText::new("No covers in list.")
                                        .color(ui.visuals().weak_text_color()),
                                );
                            }
                            for idx in 0..len {
                                let art = &mut app.dialogs.covers.list[idx];
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let tex_key = format!("mc_{idx}_{}", art.data.len());
                                        let tex_id = ensure_cached_thumbnail_texture(
                                            ctx,
                                            &mut app.dialogs.covers.textures,
                                            &tex_key,
                                            &art.data,
                                            64,
                                        );
                                        ui.image((tex_id, egui::vec2(56.0, 56.0)));

                                        let info_w = (ui.available_width() - 150.0).max(200.0);
                                        ui.vertical(|ui| {
                                            ui.set_width(info_w);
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
                                                        .desired_width(f32::INFINITY)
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
                                                if small_icon_button(
                                                    ui,
                                                    IconKind::ArrowUp,
                                                    idx > 0,
                                                )
                                                .clicked()
                                                {
                                                    swap_pair = Some((idx, idx - 1));
                                                }
                                            },
                                        );
                                    });
                                });
                            }
                        });
                    });
                },
            );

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
                    match std::fs::write(&save_path, art.data.as_ref()) {
                        Ok(()) => {
                            app.status_message = format!("Saved cover to {}.", save_path.display());
                        }
                        Err(e) => {
                            tracing::warn!(path = %save_path.display(), error = %e, "Failed saving cover image");
                            app.status_message = format!("Failed saving cover: {e}");
                        }
                    }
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
                        Err(e) => {
                            tracing::warn!(path = %path.display(), error = %e, "Failed loading cover image in Manage Covers dialog");
                            app.status_message = e;
                        }
                    }
                }
                if ui.button("Paste from Clipboard").clicked() {
                    match paste_cover_from_clipboard(CoverKind::Front) {
                        Ok(art) => {
                            app.dialogs.covers.list.push(art);
                            app.dialogs.covers.textures.clear();
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "Failed pasting cover image from clipboard");
                            app.status_message = e;
                        }
                    }
                }
            });

            ui.separator();
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui.button(s.btn_apply).clicked() {
                    should_apply = true;
                }
            });
        });

    if should_apply {
        let covers: Vec<CoverArt> = std::mem::take(&mut app.dialogs.covers.list);
        let merge_mode = app.dialogs.covers.merge;
        app.apply_managed_covers(covers, merge_mode);
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.covers.textures.clear();
        app.dialogs.active = ActiveDialog::None;
    }
}

