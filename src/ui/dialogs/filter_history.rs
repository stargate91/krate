use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::settings::FilterHistoryEntry;
use crate::ui::dialogs::{
    dialog_bottom_panel, dialog_footer, dialog_scroll_box, dialog_window,
    insert_snippet_into_text_edit,
};
use crate::ui::table::filter_menu::{FilterMenuAction, render_filter_helper_menu_button};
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
            .open_with(&app.settings.history.filter_entries);
    }

    let s = app.strings();
    let mut open = true;
    let mut commit_ok = false;
    let mut cancel_clicked = false;
    let mut apply_selected = false;

    dialog_window(
        ctx,
        "filter_history_manage_dialog_v2",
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
            let label_w = 88.0;

            ui.add_enabled_ui(has_sel, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized([label_w, 20.0], egui::Label::new(s.lbl_name));
                    let name_resp = ui.add(
                        egui::TextEdit::singleline(&mut active_entry.name)
                            .id(name_edit_id)
                            .desired_width(f32::INFINITY),
                    );
                    if state.focus_name_requested {
                        name_resp.request_focus();
                        state.focus_name_requested = false;
                    }
                });

                ui.horizontal(|ui| {
                    ui.add_sized([label_w, 20.0], egui::Label::new(s.lbl_filter));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                        ui.add(
                            egui::TextEdit::singleline(&mut active_entry.filter)
                                .id(filter_edit_id)
                                .desired_width(f32::INFINITY),
                        );
                    });
                });

                ui.horizontal_top(|ui| {
                    ui.add_sized([label_w, 20.0], egui::Label::new(s.lbl_description));
                    ui.add(
                        egui::TextEdit::multiline(&mut active_entry.description)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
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

        let btn_col_w = 104.0;
        egui::Panel::right("filter_hist_btns_panel")
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .exact_size(btn_col_w + 8.0)
            .show(ui, |ui| {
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
                        .add_enabled_ui(sel.is_some(), |ui| {
                            ui.add_sized(btn_size, egui::Button::new(s.btn_duplicate))
                        })
                        .inner
                        .clicked()
                        && let Some(idx) = sel
                    {
                        let cloned = state.draft[idx].clone();
                        state.draft.insert(idx + 1, cloned);
                        state.selected_idx = Some(idx + 1);
                    }
                    if ui
                        .add_enabled_ui(sel.is_some(), |ui| {
                            ui.add_sized(btn_size, egui::Button::new(s.btn_delete))
                        })
                        .inner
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
                        .add_enabled_ui(sel.is_some_and(|i| i > 0), |ui| {
                            ui.add_sized(btn_size, egui::Button::new(s.btn_move_up))
                        })
                        .inner
                        .clicked()
                        && let Some(idx) = sel
                        && idx > 0
                    {
                        state.draft.swap(idx, idx - 1);
                        state.selected_idx = Some(idx - 1);
                    }
                    if ui
                        .add_enabled_ui(sel.is_some_and(|i| i + 1 < state.draft.len()), |ui| {
                            ui.add_sized(btn_size, egui::Button::new(s.btn_move_down))
                        })
                        .inner
                        .clicked()
                        && let Some(idx) = sel
                        && idx + 1 < state.draft.len()
                    {
                        state.draft.swap(idx, idx + 1);
                        state.selected_idx = Some(idx + 1);
                    }
                });
            });

        dialog_scroll_box(ui, "filter_hist_list_scroll", |ui| {
            let row_count = state.draft.len();
            TableBuilder::new(ui)
                .id_salt("filter_hist_entries_table")
                .striped(true)
                .sense(egui::Sense::click())
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(28.0).clip(true))
                .column(Column::initial(130.0).at_least(80.0).clip(true))
                .column(Column::remainder().at_least(120.0).clip(true))
                .header(20.0, |mut header| {
                    header.col(|ui| {
                        ui.strong("#");
                    });
                    header.col(|ui| {
                        ui.strong(name_col_hdr);
                    });
                    header.col(|ui| {
                        ui.strong(filter_col_hdr);
                    });
                })
                .body(|body| {
                    body.rows(20.0, row_count, |mut row| {
                        let idx = row.index();
                        let entry = &state.draft[idx];
                        let is_sel = state.selected_idx == Some(idx);
                        row.set_selected(is_sel);

                        row.col(|ui| {
                            ui.add(egui::Label::new(format!("{}", idx + 1)).selectable(false));
                        });
                        row.col(|ui| {
                            let name_text = if entry.name.trim().is_empty() {
                                "-"
                            } else {
                                entry.name.as_str()
                            };
                            ui.add(
                                egui::Label::new(name_text)
                                    .truncate()
                                    .selectable(false),
                            );
                        });
                        row.col(|ui| {
                            let filter_disp = if entry.filter.trim().is_empty() {
                                "(empty)"
                            } else {
                                entry.filter.as_str()
                            };
                            ui.add(
                                egui::Label::new(egui::RichText::new(filter_disp).monospace())
                                    .truncate()
                                    .selectable(false),
                            );
                        });

                        let resp = row.response();
                        if resp.clicked() {
                            state.selected_idx = Some(idx);
                        }
                        if resp.double_clicked() && !entry.filter.trim().is_empty() {
                            state.selected_idx = Some(idx);
                            apply_selected = true;
                        }
                    });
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
        app.settings.history.filter_entries = cleaned;
        app.settings.sync_filter_history_strings();
        if let Some(q) = selected_filter {
            app.ws.filter_query = q;
            app.settings.ui.show_filter_bar = true;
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
