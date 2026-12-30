mod actions;
mod state;

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::model::CoverKind;
use crate::ui::cover_preview::{
    aspect_cover_size, ensure_cached_thumbnail_texture, show_cover_description_modal,
};
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer, dialog_scroll_box, dialog_window};
use crate::ui::{ActiveDialog, KrateApp};

pub use state::ManageCoversDialogState;

enum RowCoverAction {
    Extract,
    Copy,
    SetKind(CoverKind),
    EditDescription,
    ApplyAll,
    Remove,
    Replace,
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

pub fn show_manage_covers_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut commit_ok = false;
    let mut cancel_clicked = false;
    let keep_aspect = app.settings.ui.cover_keep_aspect_ratio;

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

        let mut paste_clicked = false;
        dialog_bottom_panel(ui, "manage_covers_footer_panel", |ui| {
            ui.horizontal(|ui| {
                if ui.button("Paste").clicked() {
                    paste_clicked = true;
                }
                if let Some(idx) = sel
                    && app.dialogs.covers.slots[idx].track_ids.len()
                        < app.dialogs.covers.total_selected
                    && ui.button("Apply to all selected").clicked()
                {
                    app.dialogs.covers.apply_to_all_selected(idx);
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

        let row_ctx_action = render_covers_table(
            &mut app.dialogs.covers,
            ctx,
            ui,
            keep_aspect,
        );

        if paste_clicked {
            app.manage_covers_paste_from_clipboard();
        }
        if add_clicked {
            app.manage_covers_add_from_dialog();
        }

        if let Some((idx, act)) = row_ctx_action {
            match act {
                RowCoverAction::Replace => {
                    app.dialogs.covers.selected_idx = Some(idx);
                    replace_clicked = true;
                }
                RowCoverAction::Remove => {
                    app.dialogs.covers.selected_idx = Some(idx);
                    remove_clicked = true;
                }
                RowCoverAction::ApplyAll => app.dialogs.covers.apply_to_all_selected(idx),
                RowCoverAction::SetKind(k) => app.dialogs.covers.set_kind(idx, k),
                RowCoverAction::EditDescription => app.dialogs.covers.open_description_modal(idx),
                RowCoverAction::Copy => app.manage_covers_copy_slot(idx),
                RowCoverAction::Extract => app.manage_covers_extract_slot(idx),
            }
        }

        if remove_clicked && let Some(idx) = app.dialogs.covers.selected_idx {
            app.dialogs.covers.remove_slot(idx);
        }
        if replace_clicked && let Some(idx) = app.dialogs.covers.selected_idx {
            app.manage_covers_replace_from_dialog(idx);
        }
        if let Some(delta) = move_delta && let Some(idx) = app.dialogs.covers.selected_idx {
            app.dialogs.covers.move_slot(idx, delta);
        }
    });

    if app.dialogs.covers.description_modal_open {
        match show_cover_description_modal(
            ctx,
            "manage_covers_desc_modal",
            s,
            &mut app.dialogs.covers.description_draft,
        ) {
            Some(true) => app.dialogs.covers.commit_description_modal(),
            Some(false) => app.dialogs.covers.description_modal_open = false,
            None => {}
        }
    }

    if commit_ok {
        app.apply_managed_covers_slots();
        app.dialogs.active = ActiveDialog::None;
    } else if cancel_clicked || !open {
        app.dialogs.covers.reset();
        app.dialogs.active = ActiveDialog::None;
    }
}

fn render_covers_table(
    covers: &mut ManageCoversDialogState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    keep_aspect: bool,
) -> Option<(usize, RowCoverAction)> {
    let mut row_ctx_action: Option<(usize, RowCoverAction)> = None;

    dialog_scroll_box(ui, "manage_covers_scroll", |ui| {
        let len = covers.slots.len();
        if len == 0 {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new("No embedded covers on selected file(s).")
                        .color(ui.visuals().weak_text_color()),
                );
            });
            return;
        }

        let total_sel = covers.total_selected;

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
            let art = &covers.slots[idx].art;
            let tex_key = format!("mc_{idx}_{}", art.data.len());
            let tex_id = ensure_cached_thumbnail_texture(
                ctx,
                &mut covers.textures,
                &tex_key,
                &art.data,
                96,
            );
            let thumb_sz = aspect_cover_size(art, 64.0, keep_aspect, 16.0);
            let dims = match (art.width, art.height) {
                (Some(w), Some(h)) => format!("{w}x{h}"),
                _ => "?".to_string(),
            };
            rows_data.push(PreparedRow {
                tex_id,
                thumb_sz,
                present_count: covers.slots[idx].track_ids.len(),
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
                    let is_sel = covers.selected_idx == Some(idx);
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
                            ui.add(
                                egui::Label::new(egui::RichText::new(format!("{} KB", r.kb)).small())
                                    .truncate(),
                            );
                            ui.add(
                                egui::Label::new(egui::RichText::new(r.kind.label()).small())
                                    .truncate(),
                            );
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
                        covers.selected_idx = Some(idx);
                    }
                    let cur_kind = r.kind;
                    let present_cnt = r.present_count;
                    resp.context_menu(|ui| {
                        covers.selected_idx = Some(idx);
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

    row_ctx_action
}

