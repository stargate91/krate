use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::online_types::MbReleaseDetail;
use crate::core::workspace::WorkspaceState;
use crate::ui::scrollbar::krate_scroll_vertical_fill;

use super::state::OnlineSearchDialogState;
use super::{left_cell_label, left_cell_selectable};

fn format_ms(ms: Option<u64>) -> String {
    match ms {
        Some(m) => {
            let secs = m / 1000;
            format!("{:02}:{:02}", secs / 60, secs % 60)
        }
        None => "--:--".to_string(),
    }
}

pub(super) fn render_track_matcher_panes(
    online: &mut OnlineSearchDialogState,
    ws: &WorkspaceState,
    detail: &MbReleaseDetail,
    row_count: usize,
    s: &Strings,
    ui: &mut egui::Ui,
) {
    let local_len = online.local_track_ids.len();
    let total_w = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    let tracks_row_h = (ui.available_height() - 2.0).clamp(160.0, 460.0);
    let btns_w = 100.0;
    let panes_total_w = (total_w - btns_w - gap * 2.0 - 4.0).max(420.0);
    let left_pane_w = (panes_total_w * 0.5).floor();
    let right_pane_w = (panes_total_w - left_pane_w).floor();

    let mut move_delta: Option<isize> = None;
    let mut insert_gap_at: Option<usize> = None;
    let mut remove_gap_at: Option<usize> = None;
    let mut align_duration = false;
    let mut align_title = false;

    ui.horizontal_top(|ui| {
        // Left pane: Server Tracks
        ui.allocate_ui_with_layout(
            egui::vec2(left_pane_w, tracks_row_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let inner_w = ui.available_width();
                    let inner_h = ui.available_height().max(180.0);
                    ui.set_min_size(egui::vec2(inner_w, inner_h));
                    krate_scroll_vertical_fill(ui, "adjust_server_tracks_scroll", inner_h, |ui| {
                        let grid_w = (ui.available_width() - 8.0).max(200.0);
                        let trk_w = 48.0;
                        let len_w = 48.0;
                        let title_w = (grid_w - trk_w - len_w - 24.0).max(100.0);
                        egui::Grid::new("adjust_server_tracks_grid")
                            .striped(true)
                            .num_columns(3)
                            .spacing([8.0, 3.0])
                            .show(ui, |ui| {
                                left_cell_label(ui, trk_w, 18.0, egui::RichText::new("Track").strong());
                                left_cell_label(ui, title_w, 18.0, egui::RichText::new("Title").strong());
                                left_cell_label(ui, len_w, 18.0, egui::RichText::new("Length").strong());
                                ui.end_row();
                                for pos in 0..row_count {
                                    let mb_idx = pos + online.track_offset;
                                    let selected = online.selected_match_pos == pos;
                                    if let Some(tr) = detail.tracks.get(mb_idx) {
                                        let tnum = format!("{}/{:02}", tr.position, tr.total_in_disc);
                                        if left_cell_selectable(ui, trk_w, 19.0, selected, tnum).clicked() {
                                            online.selected_match_pos = pos;
                                        }
                                        if left_cell_selectable(ui, title_w, 19.0, selected, &tr.title).clicked() {
                                            online.selected_match_pos = pos;
                                        }
                                        left_cell_label(
                                            ui,
                                            len_w,
                                            19.0,
                                            egui::RichText::new(format_ms(tr.length_ms)).monospace(),
                                        );
                                    } else {
                                        left_cell_label(ui, trk_w, 19.0, "-");
                                        left_cell_label(
                                            ui,
                                            title_w,
                                            19.0,
                                            egui::RichText::new(s.lbl_mb_unmatched_track)
                                                .color(ui.visuals().weak_text_color()),
                                        );
                                        left_cell_label(ui, len_w, 19.0, "");
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                });
            },
        );

        // Right pane: Local Files
        ui.allocate_ui_with_layout(
            egui::vec2(right_pane_w, tracks_row_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let inner_w = ui.available_width();
                    let inner_h = ui.available_height().max(180.0);
                    ui.set_min_size(egui::vec2(inner_w, inner_h));
                    krate_scroll_vertical_fill(ui, "adjust_local_tracks_scroll", inner_h, |ui| {
                        let grid_w = (ui.available_width() - 8.0).max(200.0);
                        let len_w = 50.0;
                        let name_w = (grid_w - len_w - 16.0).max(120.0);
                        egui::Grid::new("adjust_local_tracks_grid")
                            .striped(true)
                            .num_columns(2)
                            .spacing([8.0, 3.0])
                            .show(ui, |ui| {
                                left_cell_label(ui, len_w, 18.0, egui::RichText::new("Length").strong());
                                left_cell_label(ui, name_w, 18.0, egui::RichText::new("Filename").strong());
                                ui.end_row();
                                for pos in 0..row_count {
                                    let selected = online.selected_match_pos == pos;
                                    let local_opt = online.local_track_ids.get(pos).copied().flatten();
                                    if let Some(tr) = local_opt.and_then(|id| ws.track_by_id(id)) {
                                        left_cell_label(
                                            ui,
                                            len_w,
                                            19.0,
                                            egui::RichText::new(tr.properties.formatted_duration())
                                                .monospace(),
                                        );
                                        if left_cell_selectable(
                                            ui,
                                            name_w,
                                            19.0,
                                            selected,
                                            &tr.file_name,
                                        )
                                        .clicked()
                                        {
                                            online.selected_match_pos = pos;
                                        }
                                    } else {
                                        left_cell_label(ui, len_w, 19.0, "");
                                        let lbl = if pos < local_len { "—" } else { "" };
                                        if left_cell_selectable(
                                            ui,
                                            name_w,
                                            19.0,
                                            selected,
                                            egui::RichText::new(lbl)
                                                .color(ui.visuals().weak_text_color()),
                                        )
                                        .clicked()
                                        {
                                            online.selected_match_pos = pos;
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                });
            },
        );

        // Far right alignment buttons
        ui.vertical(|ui| {
            ui.set_width(btns_w);
            ui.spacing_mut().item_spacing.y = 4.0;
            let pos = online.selected_match_pos;
            let can_up = pos > 0 && pos < local_len;
            let can_down = pos + 1 < local_len;
            if ui
                .add_enabled(can_up, egui::Button::new("Move up").min_size(egui::vec2(96.0, 22.0)))
                .clicked()
            {
                move_delta = Some(-1);
            }
            if ui
                .add_enabled(
                    can_down,
                    egui::Button::new("Move down").min_size(egui::vec2(96.0, 22.0)),
                )
                .clicked()
            {
                move_delta = Some(1);
            }
            ui.add_space(4.0);
            if ui
                .add(egui::Button::new("Align Length").min_size(egui::vec2(96.0, 22.0)))
                .on_hover_text(s.tip_mb_auto_align)
                .clicked()
            {
                align_duration = true;
            }
            if ui
                .add(egui::Button::new("Align Title").min_size(egui::vec2(96.0, 22.0)))
                .on_hover_text("Sort local tracks to match release titles")
                .clicked()
            {
                align_title = true;
            }
            if pos < local_len {
                let is_gap = online.local_track_ids[pos].is_none();
                if is_gap {
                    if ui
                        .add(egui::Button::new("Remove gap").min_size(egui::vec2(96.0, 22.0)))
                        .clicked()
                    {
                        remove_gap_at = Some(pos);
                    }
                } else if ui
                    .add(egui::Button::new("Insert gap").min_size(egui::vec2(96.0, 22.0)))
                    .on_hover_text("Insert missing track gap here")
                    .clicked()
                {
                    insert_gap_at = Some(pos);
                }
            }
        });
    });

    if let Some(delta) = move_delta {
        online.move_selected_slot(delta);
    }
    if align_duration {
        online.align_slots_by_duration(ws, detail);
    }
    if align_title {
        online.align_slots_by_title(ws, detail);
    }
    if let Some(pos) = insert_gap_at {
        online.insert_gap_at(pos, detail.tracks.len());
    }
    if let Some(pos) = remove_gap_at {
        online.remove_gap_at(pos);
    }
}
