use std::collections::{HashMap, HashSet};

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::cover_ops::load_cover_from_image_file_typed;
use crate::core::model::{CoverArt, CoverKind};
use crate::core::platform::{copy_cover_to_clipboard, paste_cover_from_clipboard};
use crate::ui::cover_preview::ensure_cached_thumbnail_texture;
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer, dialog_scroll_box, dialog_window};
use crate::ui::{ActiveDialog, KrateApp};

#[derive(Debug, Clone)]
pub struct ManagedCoverSlot {
    pub art: CoverArt,
    pub track_ids: HashSet<u64>,
}

#[derive(Default)]
pub struct ManageCoversDialogState {
    pub slots: Vec<ManagedCoverSlot>,
    pub total_selected: usize,
    pub selected_idx: Option<usize>,
    pub ordered_track_ids: Vec<u64>,
    pub initial_per_track: HashMap<u64, Vec<CoverArt>>,
    pub textures: HashMap<String, egui::TextureHandle>,
    pub description_modal_open: bool,
    pub description_draft: String,
}

fn paint_presence_badge(ui: &mut egui::Ui, present_count: usize, total_selected: usize) {
    let all_present = total_selected > 0 && present_count >= total_selected;
    let color = ui.visuals().text_color();
    ui.allocate_ui_with_layout(
        egui::vec2(26.0, 40.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
            let p = ui.painter();
            let c = rect.center();
            let r = 5.5;
            if all_present {
                p.circle_filled(c, r, color);
            } else {
                p.circle_stroke(c, r, egui::Stroke::new(1.3, color));
                let steps = 16;
                let mut pts = Vec::with_capacity(steps + 2);
                pts.push(c);
                for i in 0..=steps {
                    let angle = std::f32::consts::FRAC_PI_2
                        + (i as f32 / steps as f32) * std::f32::consts::PI;
                    pts.push(egui::pos2(c.x + r * angle.cos(), c.y + r * angle.sin()));
                }
                p.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
            }
            ui.label(egui::RichText::new(present_count.to_string()).small());
        },
    );
}

fn aspect_thumb_size(art: &CoverArt, max_dim: f32, keep_aspect: bool) -> egui::Vec2 {
    if !keep_aspect {
        return egui::vec2(max_dim, max_dim);
    }
    match (art.width, art.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => {
            let wf = w as f32;
            let hf = h as f32;
            if wf >= hf {
                egui::vec2(max_dim, (max_dim * (hf / wf)).max(16.0))
            } else {
                egui::vec2((max_dim * (wf / hf)).max(16.0), max_dim)
            }
        }
        _ => egui::vec2(max_dim, max_dim),
    }
}

pub fn show_manage_covers_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut commit_ok = false;
    let mut cancel_clicked = false;
    let keep_aspect = app.settings.cover_keep_aspect_ratio;

    dialog_window(
        ctx,
        "manage_covers_v4",
        "Manage Covers",
        &mut open,
        [540.0, 400.0],
        [440.0, 300.0],
    )
    .show(ctx, |ui| {
        let sel = app
            .dialogs
            .covers
            .selected_idx
            .filter(|&i| i < app.dialogs.covers.slots.len());
        app.dialogs.covers.selected_idx = sel;

        dialog_bottom_panel(ui, "manage_covers_footer_panel", |ui| {
            ui.horizontal(|ui| {
                if ui.button("Paste").clicked() {
                    match paste_cover_from_clipboard(CoverKind::Front) {
                        Ok(art) => {
                            let all_ids: HashSet<u64> =
                                app.dialogs.covers.ordered_track_ids.iter().copied().collect();
                            app.dialogs.covers.slots.push(ManagedCoverSlot {
                                art,
                                track_ids: all_ids,
                            });
                            app.dialogs.covers.selected_idx =
                                Some(app.dialogs.covers.slots.len() - 1);
                            app.dialogs.covers.textures.clear();
                        }
                        Err(e) => {
                            app.status_message = e;
                        }
                    }
                }
                if let Some(idx) = sel
                    && app.dialogs.covers.slots[idx].track_ids.len()
                        < app.dialogs.covers.total_selected
                    && ui.button("Apply to all selected").clicked()
                {
                    let all_ids: HashSet<u64> =
                        app.dialogs.covers.ordered_track_ids.iter().copied().collect();
                    app.dialogs.covers.slots[idx].track_ids = all_ids;
                }
                dialog_footer(ui, |ui| {
                    if ui.button(s.btn_cancel).clicked() {
                        cancel_clicked = true;
                    }
                    if ui.button(s.btn_ok).clicked() {
                        commit_ok = true;
                    }
                });
            });
        });

        let btn_col_w = 104.0;
        let mut add_clicked = false;
        let mut remove_clicked = false;
        let mut replace_clicked = false;
        let mut move_delta: Option<isize> = None;

        egui::Panel::right("manage_covers_btns_panel")
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .exact_size(btn_col_w + 8.0)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(btn_col_w);
                    let btn_size = egui::vec2(btn_col_w, 24.0);
                    if ui.add_sized(btn_size, egui::Button::new("Add...")).clicked() {
                        add_clicked = true;
                    }
                    if ui
                        .add_enabled_ui(sel.is_some(), |ui| {
                            ui.add_sized(btn_size, egui::Button::new("Remove"))
                        })
                        .inner
                        .clicked()
                    {
                        remove_clicked = true;
                    }
                    if ui
                        .add_enabled_ui(sel.is_some(), |ui| {
                            ui.add_sized(btn_size, egui::Button::new("Replace..."))
                        })
                        .inner
                        .clicked()
                    {
                        replace_clicked = true;
                    }
                    ui.add_space(16.0);
                    if ui
                        .add_enabled_ui(sel.is_some_and(|i| i > 0), |ui| {
                            ui.add_sized(btn_size, egui::Button::new(s.btn_move_up))
                        })
                        .inner
                        .clicked()
                    {
                        move_delta = Some(-1);
                    }
                    if ui
                        .add_enabled_ui(
                            sel.is_some_and(|i| i + 1 < app.dialogs.covers.slots.len()),
                            |ui| ui.add_sized(btn_size, egui::Button::new(s.btn_move_down)),
                        )
                        .inner
                        .clicked()
                    {
                        move_delta = Some(1);
                    }
                });
            });

        enum RowCoverAction {
            Extract,
            Copy,
            SetKind(CoverKind),
            EditDescription,
            ApplyAll,
            Remove,
            Replace,
        }
        let mut row_ctx_action: Option<(usize, RowCoverAction)> = None;

        dialog_scroll_box(ui, "manage_covers_scroll", |ui| {
            let len = app.dialogs.covers.slots.len();
            if len == 0 {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        egui::RichText::new("No embedded covers on selected file(s).")
                            .color(ui.visuals().weak_text_color()),
                    );
                });
                return;
            }

            let total_sel = app.dialogs.covers.total_selected;

            struct PreparedRow {
                tex_id: egui::TextureId,
                thumb_sz: egui::Vec2,
                present_count: usize,
                mime: String,
                dims: String,
                kb: usize,
                kind: CoverKind,
                desc: String,
            }
            let mut rows_data = Vec::with_capacity(len);
            for idx in 0..len {
                let art = &app.dialogs.covers.slots[idx].art;
                let tex_key = format!("mc_{idx}_{}", art.data.len());
                let tex_id = ensure_cached_thumbnail_texture(
                    ctx,
                    &mut app.dialogs.covers.textures,
                    &tex_key,
                    &art.data,
                    96,
                );
                let thumb_sz = aspect_thumb_size(art, 64.0, keep_aspect);
                let dims = match (art.width, art.height) {
                    (Some(w), Some(h)) => format!("{w}x{h}"),
                    _ => "?".to_string(),
                };
                rows_data.push(PreparedRow {
                    tex_id,
                    thumb_sz,
                    present_count: app.dialogs.covers.slots[idx].track_ids.len(),
                    mime: art.mime_type.clone(),
                    dims,
                    kb: art.size_kb(),
                    kind: art.pic_type,
                    desc: art.description.clone(),
                });
            }

            TableBuilder::new(ui)
                .id_salt("manage_covers_table")
                .striped(true)
                .sense(egui::Sense::click())
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(30.0).clip(true))
                .column(Column::exact(72.0).clip(true))
                .column(Column::remainder().at_least(120.0).clip(true))
                .header(22.0, |mut header| {
                    header.col(|_| {});
                    header.col(|ui| {
                        ui.strong("Cover");
                    });
                    header.col(|ui| {
                        ui.strong("Metadata");
                    });
                })
                .body(|body| {
                    body.rows(74.0, len, |mut row| {
                        let idx = row.index();
                        let r = &rows_data[idx];
                        let is_sel = app.dialogs.covers.selected_idx == Some(idx);
                        row.set_selected(is_sel);

                        row.col(|ui| {
                            paint_presence_badge(ui, r.present_count, total_sel);
                        });
                        row.col(|ui| {
                            ui.image((r.tex_id, r.thumb_sz));
                        });
                        row.col(|ui| {
                            ui.vertical(|ui| {
                                ui.add(egui::Label::new(egui::RichText::new(&r.mime).small()).truncate());
                                ui.add(egui::Label::new(egui::RichText::new(&r.dims).small()).truncate());
                                ui.add(egui::Label::new(egui::RichText::new(format!("{} KB", r.kb)).small()).truncate());
                                ui.add(egui::Label::new(egui::RichText::new(r.kind.label()).small()).truncate());
                                if !r.desc.trim().is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&r.desc)
                                                .small()
                                                .italics()
                                                .color(ui.visuals().weak_text_color()),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                        });

                        let resp = row.response();
                        if resp.clicked() {
                            app.dialogs.covers.selected_idx = Some(idx);
                        }
                        let cur_kind = r.kind;
                        let present_cnt = r.present_count;
                        resp.context_menu(|ui| {
                            app.dialogs.covers.selected_idx = Some(idx);
                            if ui.button("Replace...").clicked() {
                                row_ctx_action = Some((idx, RowCoverAction::Replace));
                                ui.close();
                            }
                            if ui.button("Remove").clicked() {
                                row_ctx_action = Some((idx, RowCoverAction::Remove));
                                ui.close();
                            }
                            if ui.button("Extract...").clicked() {
                                row_ctx_action = Some((idx, RowCoverAction::Extract));
                                ui.close();
                            }
                            if present_cnt < total_sel && ui.button("Apply to all selected").clicked() {
                                row_ctx_action = Some((idx, RowCoverAction::ApplyAll));
                                ui.close();
                            }
                            ui.separator();
                            ui.menu_button("Set cover type", |ui| {
                                for k in CoverKind::ALL {
                                    if ui.radio(k == cur_kind, k.label()).clicked() {
                                        row_ctx_action = Some((idx, RowCoverAction::SetKind(k)));
                                        ui.close();
                                    }
                                }
                            });
                            if ui.button("Set cover description...").clicked() {
                                row_ctx_action = Some((idx, RowCoverAction::EditDescription));
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Copy").clicked() {
                                row_ctx_action = Some((idx, RowCoverAction::Copy));
                                ui.close();
                            }
                        });
                    });
                });
        });

        if add_clicked
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("Images", &["jpg", "jpeg", "png", "webp", "bmp", "gif"])
                .pick_file()
        {
            match load_cover_from_image_file_typed(&path, CoverKind::Front) {
                Ok(art) => {
                    let all_ids: HashSet<u64> =
                        app.dialogs.covers.ordered_track_ids.iter().copied().collect();
                    app.dialogs.covers.slots.push(ManagedCoverSlot {
                        art,
                        track_ids: all_ids,
                    });
                    app.dialogs.covers.selected_idx = Some(app.dialogs.covers.slots.len() - 1);
                    app.dialogs.covers.textures.clear();
                }
                Err(e) => {
                    app.status_message = e;
                }
            }
        }

        if let Some((idx, act)) = row_ctx_action {
            match act {
                RowCoverAction::Replace => replace_clicked = true,
                RowCoverAction::Remove => remove_clicked = true,
                RowCoverAction::ApplyAll => {
                    let all_ids: HashSet<u64> =
                        app.dialogs.covers.ordered_track_ids.iter().copied().collect();
                    if let Some(slot) = app.dialogs.covers.slots.get_mut(idx) {
                        slot.track_ids = all_ids;
                    }
                }
                RowCoverAction::SetKind(k) => {
                    if let Some(slot) = app.dialogs.covers.slots.get_mut(idx) {
                        slot.art.pic_type = k;
                    }
                }
                RowCoverAction::EditDescription => {
                    if let Some(slot) = app.dialogs.covers.slots.get(idx) {
                        app.dialogs.covers.description_draft = slot.art.description.clone();
                        app.dialogs.covers.description_modal_open = true;
                    }
                }
                RowCoverAction::Copy => {
                    if let Some(slot) = app.dialogs.covers.slots.get(idx) {
                        match copy_cover_to_clipboard(&slot.art) {
                            Ok(()) => app.status_message = "Cover copied to clipboard.".to_string(),
                            Err(e) => app.status_message = e,
                        }
                    }
                }
                RowCoverAction::Extract => {
                    if let Some(slot) = app.dialogs.covers.slots.get(idx) {
                        let ext = match slot.art.mime_type.as_str() {
                            "image/png" => "png",
                            "image/webp" => "webp",
                            _ => "jpg",
                        };
                        if let Some(save_path) = rfd::FileDialog::new()
                            .set_file_name(format!("cover_{}.{ext}", idx + 1))
                            .save_file()
                        {
                            match std::fs::write(&save_path, slot.art.data.as_ref()) {
                                Ok(()) => {
                                    app.status_message =
                                        format!("Saved cover to {}.", save_path.display());
                                }
                                Err(e) => {
                                    app.status_message = format!("Failed saving cover: {e}");
                                }
                            }
                        }
                    }
                }
            }
        }

        if remove_clicked && let Some(idx) = app.dialogs.covers.selected_idx {
            app.dialogs.covers.slots.remove(idx);
            app.dialogs.covers.selected_idx = if app.dialogs.covers.slots.is_empty() {
                None
            } else {
                Some(idx.min(app.dialogs.covers.slots.len() - 1))
            };
            app.dialogs.covers.textures.clear();
        }

        if replace_clicked
            && let Some(idx) = app.dialogs.covers.selected_idx
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("Images", &["jpg", "jpeg", "png", "webp", "bmp", "gif"])
                .pick_file()
        {
            let keep_kind = app.dialogs.covers.slots[idx].art.pic_type;
            match load_cover_from_image_file_typed(&path, keep_kind) {
                Ok(mut art) => {
                    art.description = app.dialogs.covers.slots[idx].art.description.clone();
                    app.dialogs.covers.slots[idx].art = art;
                    app.dialogs.covers.textures.clear();
                }
                Err(e) => {
                    app.status_message = e;
                }
            }
        }

        if let Some(delta) = move_delta
            && let Some(idx) = app.dialogs.covers.selected_idx
        {
            let target = (idx as isize + delta) as usize;
            if target < app.dialogs.covers.slots.len() {
                app.dialogs.covers.slots.swap(idx, target);
                app.dialogs.covers.selected_idx = Some(target);
                app.dialogs.covers.textures.clear();
            }
        }
    });

    if app.dialogs.covers.description_modal_open {
        let mut desc_open = true;
        let mut ok_clicked = false;
        let mut cancel_clicked = false;
        dialog_window(
            ctx,
            "manage_covers_desc_modal",
            "Set Cover Description",
            &mut desc_open,
            [360.0, 130.0],
            [280.0, 120.0],
        )
        .show(ctx, |ui| {
            ui.label("Description:");
            let te = ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.covers.description_draft)
                    .desired_width(f32::INFINITY),
            );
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
            if let Some(idx) = app.dialogs.covers.selected_idx
                && let Some(slot) = app.dialogs.covers.slots.get_mut(idx)
            {
                slot.art.description = app.dialogs.covers.description_draft.trim().to_string();
            }
            app.dialogs.covers.description_modal_open = false;
        } else if cancel_clicked || !desc_open {
            app.dialogs.covers.description_modal_open = false;
        }
    }

    if commit_ok {
        app.apply_managed_covers_slots();
        app.dialogs.active = ActiveDialog::None;
    } else if cancel_clicked || !open {
        app.dialogs.covers.slots.clear();
        app.dialogs.covers.initial_per_track.clear();
        app.dialogs.covers.ordered_track_ids.clear();
        app.dialogs.covers.textures.clear();
        app.dialogs.covers.description_modal_open = false;
        app.dialogs.active = ActiveDialog::None;
    }
}
