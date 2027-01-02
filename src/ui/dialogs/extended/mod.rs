mod cover_panel;
mod state;

use eframe::egui;

use crate::core::i18n::Strings;
use crate::ui::dialogs::{
    common_extended_field_suggestions, dialog_bottom_panel, dialog_footer, dialog_shell,
    dialog_window,
};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::ui::{ActiveDialog, KrateApp};

use cover_panel::render_extended_cover_panel;
use state::apply_extended_changes;

pub use state::ExtendedTagsDialogState;

struct DisplayRow {
    key: String,
    occ: usize,
    value: String,
    is_keep: bool,
}

fn build_display_rows(ext: &ExtendedTagsDialogState) -> Vec<DisplayRow> {
    let mut rows = Vec::new();
    for (key, val) in &ext.buffers {
        if ext.removed.contains(key) {
            continue;
        }
        let is_keep = ext.keep.get(key).copied().unwrap_or(false);
        if is_keep {
            rows.push(DisplayRow {
                key: key.clone(),
                occ: 0,
                value: "<keep>".to_string(),
                is_keep: true,
            });
            continue;
        }
        if val.is_empty() {
            continue;
        }
        for (occ, part) in val.split(r"\\").enumerate() {
            rows.push(DisplayRow {
                key: key.clone(),
                occ,
                value: part.to_string(),
                is_keep: false,
            });
        }
    }
    rows
}

fn single_line_preview(val: &str) -> String {
    if let Some((first, _)) = val.split_once('\n') {
        format!("{}…", first.trim_end_matches('\r'))
    } else {
        val.to_string()
    }
}

pub fn show_extended_tags(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;
    let mut nav_delta: Option<isize> = None;
    let mut cover_action = None;

    let win_title = if app.dialogs.extended.header_title.is_empty() {
        format!("Tags ({} file(s))", app.dialogs.extended.target_ids.len())
    } else {
        format!("Tags - {}", app.dialogs.extended.header_title)
    };

    dialog_window(
        ctx,
        "extended_tags_window_v3",
        win_title,
        &mut open,
        [760.0, 440.0],
        [560.0, 320.0],
    )
    .show(ctx, |ui| {
        dialog_bottom_panel(ui, "extended_tags_footer_panel", |ui| {
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui
                    .button(">>")
                    .on_hover_text("Apply changes and move to next track")
                    .clicked()
                {
                    nav_delta = Some(1);
                }
                if ui
                    .button("<<")
                    .on_hover_text("Apply changes and move to previous track")
                    .clicked()
                {
                    nav_delta = Some(-1);
                }
                if ui.button("OK").clicked() {
                    should_apply = true;
                }
            });
        });

        let total_w = ui.available_width();
        let body_h = (ui.available_height() - 4.0).max(200.0);
        let col_gap = 14.0;
        let cover_col_w = 192.0;
        let meta_col_w = (total_w - cover_col_w - col_gap).max(280.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = col_gap;

            // Left: Metadata (flat — no redundant group frame around the list box)
            ui.allocate_ui_with_layout(
                egui::vec2(meta_col_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.label(
                        egui::RichText::new("Metadata")
                            .small()
                            .strong()
                            .color(ui.visuals().weak_text_color()),
                    );
                    ui.add_space(4.0);
                    render_metadata_panel(&mut app.dialogs.extended, ui);
                },
            );

            // Right: Cover (flat — thumbnail + 3 icon buttons directly on window surface)
            ui.allocate_ui_with_layout(
                egui::vec2(cover_col_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.label(
                        egui::RichText::new("Cover")
                            .small()
                            .strong()
                            .color(ui.visuals().weak_text_color()),
                    );
                    ui.add_space(4.0);
                    cover_action =
                        render_extended_cover_panel(&mut app.dialogs.extended, ctx, ui);
                },
            );
        });
    });

    if let Some(act) = cover_action {
        app.dialogs.extended.handle_cover_action(act);
    }
    render_edit_field_popup(&mut app.dialogs.extended, s, ctx);

    if let Some(delta) = nav_delta {
        apply_extended_changes(app);
        app.step_extended_tags_target(delta);
    } else if should_apply {
        apply_extended_changes(app);
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn render_metadata_panel(ext: &mut ExtendedTagsDialogState, ui: &mut egui::Ui) {
    let rows = build_display_rows(ext);
    let tokens = rack_ui::theme_tokens(ui.ctx());

    // Keep selected row valid
    if let Some(ref sel) = ext.selected_row
        && !rows.iter().any(|r| r.key == sel.0 && r.occ == sel.1)
    {
        ext.selected_row = None;
    }
    let has_selection = ext.selected_row.is_some();

    let list_h = ui.available_height().max(120.0);
    let btn_strip_w = 28.0;
    let strip_gap = 6.0;
    let list_w = (ui.available_width() - btn_strip_w - strip_gap).max(180.0);

    let mut open_add = false;
    let mut open_edit_sel = false;
    let mut remove_sel = false;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = strip_gap;

        // Explicit top-down layout so rows always stack vertically inside the bordered list box.
        ui.allocate_ui_with_layout(
            egui::vec2(list_w, list_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::NONE
                    .fill(ui.visuals().extreme_bg_color)
                    .stroke(egui::Stroke::new(1.0, tokens.border_subtle))
                    .corner_radius(2.0)
                    .inner_margin(egui::Margin::same(2))
                    .show(ui, |ui| {
                        let inner_w = (list_w - 6.0).max(160.0);
                        let inner_h = (list_h - 6.0).max(100.0);
                        ui.set_width(inner_w);
                        ui.set_min_height(inner_h);
                        krate_scroll_vertical_fill(
                            ui,
                            "extended_metadata_scroll",
                            inner_h,
                            |ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    if rows.is_empty() {
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.add_space(6.0);
                                            ui.label(
                                                egui::RichText::new("No metadata fields.")
                                                    .small()
                                                    .color(ui.visuals().weak_text_color()),
                                            );
                                        });
                                        return;
                                    }

                                    let avail = ui.available_width();
                                    let key_col_w = (avail * 0.28).clamp(105.0, 165.0);
                                    let row_h = 21.0;

                                    for r in &rows {
                                        let is_sel = ext
                                            .selected_row
                                            .as_ref()
                                            .is_some_and(|(k, o)| k == &r.key && *o == r.occ);
                                        let (row_rect, resp) = ui.allocate_exact_size(
                                            egui::vec2(avail, row_h),
                                            egui::Sense::click(),
                                        );
                                        if is_sel {
                                            ui.painter().rect_filled(
                                                row_rect,
                                                1.0,
                                                tokens.accent.gamma_multiply(0.24),
                                            );
                                        } else if resp.hovered() {
                                            ui.painter().rect_filled(
                                                row_rect,
                                                1.0,
                                                ui.visuals()
                                                    .widgets
                                                    .hovered
                                                    .bg_fill
                                                    .gamma_multiply(0.5),
                                            );
                                        }

                                        let key_rect = egui::Rect::from_min_max(
                                            egui::pos2(row_rect.left() + 6.0, row_rect.top()),
                                            egui::pos2(
                                                row_rect.left() + key_col_w - 4.0,
                                                row_rect.bottom(),
                                            ),
                                        );
                                        let val_rect = egui::Rect::from_min_max(
                                            egui::pos2(
                                                row_rect.left() + key_col_w + 4.0,
                                                row_rect.top(),
                                            ),
                                            egui::pos2(row_rect.right() - 6.0, row_rect.bottom()),
                                        );

                                        let text_col = ui.visuals().text_color();
                                        let val_text = single_line_preview(&r.value);
                                        let val_col = if r.is_keep {
                                            tokens.warn
                                        } else {
                                            text_col
                                        };

                                        ui.painter()
                                            .with_clip_rect(key_rect)
                                            .text(
                                                egui::pos2(key_rect.left(), key_rect.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                &r.key,
                                                egui::FontId::proportional(12.0),
                                                text_col,
                                            );
                                        ui.painter()
                                            .with_clip_rect(val_rect)
                                            .text(
                                                egui::pos2(val_rect.left(), val_rect.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                val_text,
                                                egui::FontId::proportional(12.0),
                                                val_col,
                                            );

                                        if resp.clicked() {
                                            ext.selected_row = Some((r.key.clone(), r.occ));
                                        }
                                        if resp.double_clicked() {
                                            ext.selected_row = Some((r.key.clone(), r.occ));
                                            open_edit_sel = true;
                                        }
                                    }
                                });
                            });
                    });
            },
        );

        // Vertical strip of 3 compact icon buttons (Add / Edit / Remove)
        ui.allocate_ui_with_layout(
            egui::vec2(btn_strip_w, list_h),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if small_icon_button(ui, IconKind::Plus, true)
                    .on_hover_text("Add field...")
                    .clicked()
                {
                    open_add = true;
                }
                if small_icon_button(ui, IconKind::Edit, has_selection)
                    .on_hover_text("Edit field...")
                    .clicked()
                {
                    open_edit_sel = true;
                }
                if small_icon_button(ui, IconKind::Clear, has_selection)
                    .on_hover_text("Remove field")
                    .clicked()
                {
                    remove_sel = true;
                }
            },
        );
    });

    // Keyboard shortcuts when edit popup is not open
    if !ext.edit_popup_open && has_selection && !ui.ctx().egui_wants_keyboard_input() {
        let (enter, del, up, down) = ui.ctx().input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
            )
        });
        if enter {
            open_edit_sel = true;
        } else if del {
            remove_sel = true;
        } else if (up || down)
            && let Some(ref sel) = ext.selected_row
            && let Some(idx) = rows.iter().position(|r| r.key == sel.0 && r.occ == sel.1)
        {
            let next_idx = if up {
                idx.saturating_sub(1)
            } else {
                (idx + 1).min(rows.len() - 1)
            };
            ext.selected_row = Some((rows[next_idx].key.clone(), rows[next_idx].occ));
        }
    }

    if open_add {
        ext.open_add_popup();
    } else if open_edit_sel
        && let Some((k, occ)) = ext.selected_row.clone()
        && let Some(row) = rows.iter().find(|r| r.key == k && r.occ == occ)
    {
        ext.open_edit_popup(&k, occ, &row.value, row.is_keep);
    } else if remove_sel
        && let Some((k, occ)) = ext.selected_row.clone()
    {
        ext.remove_occurrence(&k, occ);
    }
}

fn render_edit_field_popup(ext: &mut ExtendedTagsDialogState, s: &Strings, ctx: &egui::Context) {
    if !ext.edit_popup_open {
        return;
    }
    let title = if ext.edit_popup_is_new {
        "Add Field".to_string()
    } else {
        format!(
            "Edit Field: {}",
            ext.edit_popup_orig_key.as_deref().unwrap_or("")
        )
    };
    let mut pop_open = true;
    let mut save_pop = false;
    let valid_name = !ext.edit_popup_name.trim().is_empty();
    dialog_shell(
        ctx,
        ext,
        "ext_edit_field_popup_v3",
        title,
        &mut pop_open,
        [440.0, 260.0],
        [340.0, 200.0],
        |ext, ui| {
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    ext.close_edit_popup();
                }
                if ui.add_enabled(valid_name, egui::Button::new("OK")).clicked() {
                    save_pop = true;
                }
            });
        },
        |ext, ui| {
            ui.horizontal(|ui| {
                ui.label("Field:");
                ui.add(
                    egui::TextEdit::singleline(&mut ext.edit_popup_name)
                        .desired_width(180.0)
                        .hint_text("FIELD_NAME"),
                );
                egui::ComboBox::from_id_salt("ext_edit_field_preset")
                    .width(120.0)
                    .selected_text("Presets")
                    .show_ui(ui, |ui| {
                        for &name in common_extended_field_suggestions() {
                            if ui.selectable_label(false, name).clicked() {
                                ext.edit_popup_name = name.to_string();
                            }
                        }
                    });
            });
            ui.add_space(4.0);
            ui.label("Value:");
            ui.add(
                egui::TextEdit::multiline(&mut ext.edit_popup_value)
                    .desired_width(f32::INFINITY)
                    .desired_rows(7),
            );
        },
    );
    if save_pop {
        ext.commit_edit_popup();
    } else if !pop_open {
        ext.close_edit_popup();
    }
}
