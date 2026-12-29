use eframe::egui;

use crate::core::settings::FilterHistoryEntry;
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer, dialog_window};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::ui::table::filter_menu::{
    FilterMenuAction, insert_snippet_into_text_edit, render_filter_helper_menu_button,
};
use crate::ui::{ActiveDialog, KrateApp};

#[derive(Default)]
pub struct FilterHistoryDialogState {
    pub initialized: bool,
    pub draft: Vec<FilterHistoryEntry>,
    pub selected_idx: Option<usize>,
    pub focus_name_requested: bool,
}

impl FilterHistoryDialogState {
    pub fn open_with(&mut self, entries: &[FilterHistoryEntry]) {
        self.draft = entries.to_vec();
        self.selected_idx = (!self.draft.is_empty()).then_some(0);
        self.initialized = true;
        self.focus_name_requested = false;
    }

    pub fn reset(&mut self) {
        self.initialized = false;
        self.draft.clear();
        self.selected_idx = None;
        self.focus_name_requested = false;
    }
}

pub fn show_filter_history_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    if !app.dialogs.filter_history.initialized {
        app.dialogs
            .filter_history
            .open_with(&app.settings.filter_entries);
    }

    let s = app.strings();
    let mut open = true;
    let mut commit_ok = false;
    let mut cancel_clicked = false;
    let mut apply_selected = false;

    dialog_window(
        ctx,
        "filter_history_manage_dialog_v1",
        s.dlg_filter_hist_title,
        &mut open,
        [620.0, 460.0],
        [480.0, 360.0],
    )
    .show(ctx, |ui| {
        let state = &mut app.dialogs.filter_history;
        let sel = state.selected_idx.filter(|&i| i < state.draft.len());
        state.selected_idx = sel;

        let name_col_hdr = s.lbl_name.trim_end_matches(':');
        let filter_col_hdr = s.lbl_filter.trim_end_matches(':');

        dialog_bottom_panel(ui, "filter_hist_footer_panel", |ui| {
            let has_sel = sel.is_some();
            let mut dummy_entry = FilterHistoryEntry::default();
            let active_entry = if let Some(idx) = sel {
                &mut state.draft[idx]
            } else {
                &mut dummy_entry
            };

            let filter_edit_id = ui.make_persistent_id("filter_hist_dlg_filter_edit");
            let name_edit_id = ui.make_persistent_id("filter_hist_dlg_name_edit");

            ui.add_enabled_ui(has_sel, |ui| {
                let avail_w = ui.available_width();
                let label_w = 88.0;
                let input_w = (avail_w - label_w - 42.0).max(180.0);

                ui.horizontal(|ui| {
                    ui.add_sized([label_w, 20.0], egui::Label::new(s.lbl_name));
                    let name_resp = ui.add(
                        egui::TextEdit::singleline(&mut active_entry.name)
                            .id(name_edit_id)
                            .desired_width(input_w + 30.0),
                    );
                    if state.focus_name_requested {
                        name_resp.request_focus();
                        state.focus_name_requested = false;
                    }
                });

                ui.horizontal(|ui| {
                    ui.add_sized([label_w, 20.0], egui::Label::new(s.lbl_filter));
                    ui.add(
                        egui::TextEdit::singleline(&mut active_entry.filter)
                            .id(filter_edit_id)
                            .desired_width(input_w),
                    );
                    if let Some(FilterMenuAction::Insert { text, cursor_back }) =
                        render_filter_helper_menu_button(
                            ui,
                            s,
                            "filter_hist_dlg_helper",
                            false,
                            false,
                        )
                    {
                        insert_snippet_into_text_edit(
                            ctx,
                            filter_edit_id,
                            &mut active_entry.filter,
                            &text,
                            cursor_back,
                        );
                    }
                });

                ui.horizontal_top(|ui| {
                    ui.add_sized([label_w, 20.0], egui::Label::new(s.lbl_description));
                    ui.add(
                        egui::TextEdit::multiline(&mut active_entry.description)
                            .desired_rows(3)
                            .desired_width(input_w + 30.0),
                    );
                });
            });

            ui.separator();

            let can_apply = sel
                .and_then(|i| state.draft.get(i))
                .is_some_and(|e| !e.filter.trim().is_empty());

            ui.horizontal(|ui| {
                if ui
                    .add_enabled(can_apply, egui::Button::new(s.btn_apply_filter))
                    .clicked()
                {
                    apply_selected = true;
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

        ui.strong(s.dlg_filter_hist_section);
        ui.add_space(4.0);

        let list_h = (ui.available_height() - 4.0).max(120.0);
        let btn_col_w = 104.0;
        let list_w = (ui.available_width() - btn_col_w - 10.0).max(240.0);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(list_w, list_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let iw = ui.available_width();
                        let ih = ui.available_height().max(100.0);
                        ui.set_min_size(egui::vec2(iw, ih));
                        krate_scroll_vertical_fill(ui, "filter_hist_list_scroll", ih, |ui| {
                            let name_w = (iw * 0.28).clamp(80.0, 180.0);
                            let filter_w = (iw - name_w - 48.0).max(120.0);

                            egui::Grid::new("filter_hist_entries_grid")
                                .striped(true)
                                .num_columns(3)
                                .spacing([8.0, 3.0])
                                .show(ui, |ui| {
                                    ui.strong("#");
                                    ui.add_sized([name_w, 18.0], egui::Label::new(egui::RichText::new(name_col_hdr).strong()));
                                    ui.add_sized([filter_w, 18.0], egui::Label::new(egui::RichText::new(filter_col_hdr).strong()));
                                    ui.end_row();

                                    for (idx, entry) in state.draft.iter().enumerate() {
                                        let is_sel = state.selected_idx == Some(idx);
                                        if ui
                                            .selectable_label(is_sel, format!("{}", idx + 1))
                                            .clicked()
                                        {
                                            state.selected_idx = Some(idx);
                                        }
                                        let name_text = if entry.name.trim().is_empty() {
                                            "-"
                                        } else {
                                            entry.name.as_str()
                                        };
                                        if ui
                                            .add_sized(
                                                [name_w, 18.0],
                                                egui::Button::selectable(
                                                    is_sel,
                                                    egui::RichText::new(name_text),
                                                ),
                                            )
                                            .clicked()
                                        {
                                            state.selected_idx = Some(idx);
                                        }
                                        let filter_disp = if entry.filter.trim().is_empty() {
                                            "(empty)"
                                        } else {
                                            entry.filter.as_str()
                                        };
                                        let filt_resp = ui.add_sized(
                                            [filter_w, 18.0],
                                            egui::Button::selectable(
                                                is_sel,
                                                egui::RichText::new(filter_disp).monospace(),
                                            ),
                                        );
                                        if filt_resp.clicked() {
                                            state.selected_idx = Some(idx);
                                        }
                                        if filt_resp.double_clicked() && !entry.filter.trim().is_empty() {
                                            state.selected_idx = Some(idx);
                                            apply_selected = true;
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                    });
                },
            );

            ui.vertical(|ui| {
                ui.set_width(btn_col_w);
                let btn_size = egui::vec2(btn_col_w, 24.0);
                if ui.add_sized(btn_size, egui::Button::new(s.btn_new)).clicked() {
                    let insert_at = state
                        .selected_idx
                        .map(|i| (i + 1).min(state.draft.len()))
                        .unwrap_or(state.draft.len());
                    state.draft.insert(insert_at, FilterHistoryEntry::default());
                    state.selected_idx = Some(insert_at);
                    state.focus_name_requested = true;
                }
                if ui
                    .add_enabled(
                        sel.is_some(),
                        egui::Button::new(s.btn_duplicate).min_size(btn_size),
                    )
                    .clicked()
                    && let Some(idx) = sel
                {
                    let cloned = state.draft[idx].clone();
                    state.draft.insert(idx + 1, cloned);
                    state.selected_idx = Some(idx + 1);
                }
                if ui
                    .add_enabled(
                        sel.is_some(),
                        egui::Button::new(s.btn_delete).min_size(btn_size),
                    )
                    .clicked()
                    && let Some(idx) = sel
                {
                    state.draft.remove(idx);
                    state.selected_idx = if state.draft.is_empty() {
                        None
                    } else {
                        Some(idx.min(state.draft.len() - 1))
                    };
                }
                ui.add_space(6.0);
                if ui
                    .add_enabled(
                        sel.is_some_and(|i| i > 0),
                        egui::Button::new(s.btn_move_up).min_size(btn_size),
                    )
                    .clicked()
                    && let Some(idx) = sel
                    && idx > 0
                {
                    state.draft.swap(idx, idx - 1);
                    state.selected_idx = Some(idx - 1);
                }
                if ui
                    .add_enabled(
                        sel.is_some_and(|i| i + 1 < state.draft.len()),
                        egui::Button::new(s.btn_move_down).min_size(btn_size),
                    )
                    .clicked()
                    && let Some(idx) = sel
                    && idx + 1 < state.draft.len()
                {
                    state.draft.swap(idx, idx + 1);
                    state.selected_idx = Some(idx + 1);
                }
            });
        });
    });

    if commit_ok || apply_selected {
        let selected_filter = apply_selected
            .then(|| {
                app.dialogs
                    .filter_history
                    .selected_idx
                    .and_then(|i| app.dialogs.filter_history.draft.get(i))
                    .map(|e| e.filter.trim().to_string())
            })
            .flatten()
            .filter(|f| !f.is_empty());

        let cleaned: Vec<FilterHistoryEntry> = app
            .dialogs
            .filter_history
            .draft
            .drain(..)
            .filter(|e| {
                !e.name.trim().is_empty()
                    || !e.filter.trim().is_empty()
                    || !e.description.trim().is_empty()
            })
            .collect();
        app.settings.filter_entries = cleaned;
        app.settings.sync_filter_history_strings();
        if let Some(q) = selected_filter {
            app.ws.filter_query = q;
            app.settings.show_filter_bar = true;
            app.ws.view_dirty = true;
        }
        app.ui_rev = app.ui_rev.wrapping_add(1);
        app.dialogs.filter_history.reset();
        app.dialogs.active = ActiveDialog::None;
    } else if cancel_clicked || !open {
        app.dialogs.filter_history.reset();
        app.dialogs.active = ActiveDialog::None;
    }
}

