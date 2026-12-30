use std::time::{Duration, Instant};

use eframe::egui;

use crate::ui::combo_input::combo_text_input;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical;
use crate::ui::dialogs::insert_snippet_into_text_edit;
use crate::ui::table::filter_menu::{FilterMenuAction, render_filter_helper_menu_button};
use crate::ui::{ActiveDialog, KrateApp};

fn schedule_or_apply_filter_refresh(app: &mut KrateApp, ctx: &egui::Context) {
    if app.ws.tracks.len() > 500 {
        app.table.pending_filter_refresh = Some(Instant::now() + Duration::from_millis(150));
        ctx.request_repaint_after(Duration::from_millis(150));
    } else {
        app.table.pending_filter_refresh = None;
        app.ws.view_dirty = true;
    }
}

pub fn show_filter_bar(app: &mut KrateApp, ui: &mut egui::Ui) {
    if !app.settings.ui.show_filter_bar {
        return;
    }

    let s = app.strings();
    let frame = egui::Frame::side_top_panel(ui.style())
        .inner_margin(egui::Margin::symmetric(8, 4));

    egui::Panel::bottom("bottom_filter_bar")
        .frame(frame)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                if small_icon_button(ui, IconKind::Clear, true)
                    .on_hover_text(s.filter_hide_bar)
                    .clicked()
                {
                    app.settings.ui.show_filter_bar = false;
                    app.ws.view_dirty = true;
                }

                ui.label(s.table_filter_label);

                let vis_len = app.ws.visible_indices.len();
                let tot_len = app.ws.tracks.len();
                let manual_mode = app.ws.manual_order_mode;
                let match_text = format!(
                    "{} {}{}",
                    vis_len,
                    s.table_matches_word,
                    if manual_mode { " [Manual]" } else { "" }
                );
                let (mod_w, match_w) = if let Some((cv, ct, cm, cl, mw, tw)) =
                    app.table.filter_bar_width_cache
                    && cv == vis_len
                    && ct == tot_len
                    && cm == manual_mode
                    && cl == s.table_modified_only
                {
                    (mw, tw)
                } else {
                    let body_font = egui::TextStyle::Body.resolve(ui.style());
                    let small_font = egui::TextStyle::Small.resolve(ui.style());
                    let text_col = ui.visuals().text_color();
                    let mw = ui
                        .painter()
                        .layout_no_wrap(s.table_modified_only.to_string(), body_font, text_col)
                        .size()
                        .x;
                    let tw = ui
                        .painter()
                        .layout_no_wrap(match_text.clone(), small_font, text_col)
                        .size()
                        .x;
                    app.table.filter_bar_width_cache =
                        Some((vis_len, tot_len, manual_mode, s.table_modified_only, mw, tw));
                    (mw, tw)
                };

                let clear_btn_w = if app.ws.filter_query.is_empty() { 0.0 } else { 24.0 };
                let right_cluster_w =
                    30.0 + clear_btn_w + 12.0 + 26.0 + mod_w + match_w + 36.0;
                let combo_w = (ui.available_width() - right_cluster_w).max(160.0);

                let filter_edit_id = ui.make_persistent_id("bottom_filter_text_edit");
                let mut picked_hist: Option<String> = None;
                let mut open_manage_from_hist = false;

                let resp = combo_text_input(
                    ui,
                    filter_edit_id,
                    &mut app.ws.filter_query,
                    Some(combo_w),
                    Some(s.table_filter_hint),
                    s.filter_history_tip,
                    320.0,
                    |ui, popup_w| {
                        let row_w = (popup_w - 16.0).max(200.0);
                        let entries: Vec<_> = app
                            .settings
                            .history
                            .filter_entries
                            .iter()
                            .filter(|e| !e.filter.trim().is_empty())
                            .collect();
                        if entries.is_empty() {
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(s.filter_history_empty)
                                    .small()
                                    .color(ui.visuals().weak_text_color()),
                            );
                            ui.add_space(6.0);
                        } else {
                            krate_scroll_vertical(
                                ui,
                                "filter_history_dropdown_scroll",
                                Some(260.0),
                                |ui| {
                                    for entry in entries {
                                        let row_resp = if entry.name.trim().is_empty() {
                                            ui.add(
                                                egui::Button::selectable(
                                                    false,
                                                    egui::RichText::new(&entry.filter).monospace(),
                                                )
                                                .truncate()
                                                .min_size(egui::vec2(row_w, 20.0)),
                                            )
                                        } else {
                                            let mut job = egui::text::LayoutJob::default();
                                            let strong_color = ui.visuals().strong_text_color();
                                            let weak_color = ui.visuals().weak_text_color();
                                            job.append(
                                                entry.name.trim(),
                                                0.0,
                                                egui::TextFormat::simple(
                                                    egui::TextStyle::Body.resolve(ui.style()),
                                                    strong_color,
                                                ),
                                            );
                                            job.append(
                                                "  —  ",
                                                0.0,
                                                egui::TextFormat::simple(
                                                    egui::TextStyle::Small.resolve(ui.style()),
                                                    weak_color,
                                                ),
                                            );
                                            job.append(
                                                &entry.filter,
                                                0.0,
                                                egui::TextFormat::simple(
                                                    egui::TextStyle::Monospace.resolve(ui.style()),
                                                    weak_color,
                                                ),
                                            );
                                            ui.add(
                                                egui::Button::selectable(false, job)
                                                    .truncate()
                                                    .min_size(egui::vec2(row_w, 20.0)),
                                            )
                                        };
                                        let tip = if entry.description.trim().is_empty() {
                                            entry.filter.clone()
                                        } else {
                                            format!("{}\n{}", entry.description.trim(), entry.filter)
                                        };
                                        if row_resp.on_hover_text(tip).clicked() {
                                            picked_hist = Some(entry.filter.clone());
                                            ui.close();
                                        }
                                    }
                                },
                            );
                        }
                        ui.separator();
                        if ui.button(s.filter_manage_history).clicked() {
                            open_manage_from_hist = true;
                            ui.close();
                        }
                    },
                );

                if app.filter_focus_requested {
                    resp.request_focus();
                    app.filter_focus_requested = false;
                }
                if resp.changed() {
                    app.filter_dirty_for_history = true;
                    if app.settings.ui.filter_auto_apply {
                        schedule_or_apply_filter_refresh(app, ui.ctx());
                    }
                }
                let enter_pressed = resp.lost_focus()
                    && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
                if enter_pressed {
                    app.settings.record_filter_history(&app.ws.filter_query);
                    app.filter_dirty_for_history = false;
                    app.table.pending_filter_refresh = None;
                    app.ws.view_dirty = true;
                    app.ui_rev = app.ui_rev.wrapping_add(1);
                } else if resp.lost_focus() && app.filter_dirty_for_history {
                    app.settings.record_filter_history(&app.ws.filter_query);
                    app.filter_dirty_for_history = false;
                    app.table.pending_filter_refresh = None;
                    app.ws.view_dirty = true;
                    app.ui_rev = app.ui_rev.wrapping_add(1);
                }
                resp.on_hover_text(s.table_filter_tooltip);

                if let Some(q) = picked_hist {
                    app.ws.filter_query = q;
                    app.settings.record_filter_history(&app.ws.filter_query);
                    app.filter_dirty_for_history = false;
                    app.table.pending_filter_refresh = None;
                    app.ws.view_dirty = true;
                    app.filter_focus_requested = true;
                    app.ui_rev = app.ui_rev.wrapping_add(1);
                }

                // Mp3tag-style [▶] Filter helper menu
                if let Some(action) = render_filter_helper_menu_button(
                    ui,
                    s,
                    "main_filter_helper",
                    true,
                    app.settings.ui.filter_auto_apply,
                ) {
                    match action {
                        FilterMenuAction::Insert { text, cursor_back } => {
                            insert_snippet_into_text_edit(
                                ui.ctx(),
                                filter_edit_id,
                                &mut app.ws.filter_query,
                                &text,
                                cursor_back,
                            );
                            app.filter_dirty_for_history = true;
                            if app.settings.ui.filter_auto_apply {
                                schedule_or_apply_filter_refresh(app, ui.ctx());
                            }
                        }
                        FilterMenuAction::OpenManageHistory => {
                            open_manage_from_hist = true;
                        }
                        FilterMenuAction::ToggleAutoApply => {
                            app.settings.ui.filter_auto_apply = !app.settings.ui.filter_auto_apply;
                            if app.settings.ui.filter_auto_apply {
                                app.table.pending_filter_refresh = None;
                                app.ws.view_dirty = true;
                            }
                            app.ui_rev = app.ui_rev.wrapping_add(1);
                        }
                    }
                }

                if open_manage_from_hist {
                    app.dialogs
                        .filter_history
                        .open_with(&app.settings.history.filter_entries);
                    app.dialogs.active = ActiveDialog::FilterHistory;
                }

                if !app.ws.filter_query.is_empty()
                    && small_icon_button(ui, IconKind::Clear, true)
                        .on_hover_text(s.table_clear_filter)
                        .clicked()
                {
                    app.ws.filter_query.clear();
                    app.filter_dirty_for_history = false;
                    app.table.pending_filter_refresh = None;
                    app.ws.view_dirty = true;
                }

                ui.separator();
                if ui
                    .checkbox(&mut app.settings.ui.show_only_dirty, s.table_modified_only)
                    .changed()
                {
                    app.table.pending_filter_refresh = None;
                    app.ws.view_dirty = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(match_text)
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    );
                });
            });
        });
}
