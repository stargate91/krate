use std::collections::HashMap;

use eframe::egui;

use crate::core::numbering::{NumberingOptions, apply_track_numbering, preview_track_numbering};
use crate::ui::dialogs::{dialog_footer, dialog_window, format_string_field};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::ui::{ActiveDialog, KrateApp};

pub fn show_track_numbering(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    dialog_window(
        ctx,
        "track_numbering_v2",
        s.dlg_num_title,
        &mut open,
        [680.0, 500.0],
        [540.0, 380.0],
    )
    .show(ctx, |ui| {
            ui.columns(2, |cols| {
                cols[0].checkbox(&mut app.dialogs.numbering.enable_track, "Number Tracks");
                cols[0].add_enabled_ui(app.dialogs.numbering.enable_track, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(s.dlg_num_start);
                        ui.add(egui::DragValue::new(&mut app.dialogs.numbering.start_at).range(1..=9999));
                        ui.label(s.dlg_num_pad);
                        ui.add(egui::DragValue::new(&mut app.dialogs.numbering.zero_pad).range(1..=4));
                    });
                    ui.checkbox(&mut app.dialogs.numbering.save_total, s.dlg_num_save_total);
                    ui.checkbox(
                        &mut app.dialogs.numbering.auto_pad_by_total,
                        "Auto-pad to group track count width (e.g. 001 for 100+)",
                    );
                    ui.checkbox(&mut app.dialogs.numbering.reset_per_folder, s.dlg_num_reset_folder);
                    ui.checkbox(&mut app.dialogs.numbering.reset_per_disc, s.dlg_num_reset_disc);
                    ui.checkbox(
                        &mut app.dialogs.numbering.reset_track_on_next_disc,
                        "Reset track counter on next disc",
                    );
                });

                cols[1].checkbox(&mut app.dialogs.numbering.enable_disc, "Number Discs");
                cols[1].add_enabled_ui(app.dialogs.numbering.enable_disc, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Start disc at:");
                        ui.add(egui::DragValue::new(&mut app.dialogs.numbering.disc_start_at).range(1..=999));
                        ui.label("Pad:");
                        ui.add(egui::DragValue::new(&mut app.dialogs.numbering.disc_zero_pad).range(1..=3));
                    });
                    ui.checkbox(&mut app.dialogs.numbering.save_disc_total, "Save disc total");
                    ui.checkbox(
                        &mut app.dialogs.numbering.next_disc_on_folder,
                        "Next disc on change of folder",
                    );
                    ui.horizontal(|ui| {
                        ui.label("Next disc on field:");
                        format_string_field(
                            ui,
                            "num_next_disc_fld",
                            &mut app.dialogs.numbering.next_disc_on_field,
                            110.0,
                            &app.settings.pattern_history,
                            &mut app.settings.favorite_patterns,
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Reset disc on field:");
                        format_string_field(
                            ui,
                            "num_reset_disc_fld",
                            &mut app.dialogs.numbering.reset_disc_on_field,
                            110.0,
                            &app.settings.pattern_history,
                            &mut app.settings.favorite_patterns,
                        );
                    });
                });
            });

            ui.separator();
            let cache_key = (app.ui_rev, app.dialogs.numbering.clone());
            let previews = {
                let ws = &app.ws;
                let opts = &app.dialogs.numbering;
                app.dialogs.numbering_preview.get_or_compute(cache_key, || {
                    let targets = ws.target_tracks_for_tool();
                    preview_track_numbering(&targets, opts)
                })
            };
            ui.label(format!("Live preview ({} tracks):", previews.len()));

            let prev_w = ui.available_width();
            let prev_h = (ui.available_height() - 40.0).max(180.0);
            ui.allocate_ui_with_layout(
                egui::vec2(prev_w, prev_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let iw = ui.available_width();
                        let ih = ui.available_height().max(160.0);
                        ui.set_min_size(egui::vec2(iw, ih));
                        krate_scroll_vertical_fill(ui, "numbering_preview_scroll", ih, |ui| {
                            egui::Grid::new("numbering_preview_grid")
                                .striped(true)
                                .num_columns(5)
                                .show(ui, |ui| {
                                    ui.strong(s.col_filename);
                                    ui.strong("Old Track");
                                    ui.strong("New Track");
                                    ui.strong("Old Disc");
                                    ui.strong("New Disc");
                                    ui.end_row();
                                    for row in previews.iter().take(200) {
                                        ui.label(&row.file_name);
                                        let old_fmt = if row.old_total.is_empty() {
                                            row.old_track.clone()
                                        } else {
                                            format!("{}/{}", row.old_track, row.old_total)
                                        };
                                        let new_fmt = if app.dialogs.numbering.enable_track
                                            && app.dialogs.numbering.save_total
                                        {
                                            format!("{}/{}", row.new_track, row.new_total)
                                        } else {
                                            row.new_track.clone()
                                        };
                                        let old_d = if row.old_disc_total.is_empty() {
                                            row.old_disc.clone()
                                        } else {
                                            format!("{}/{}", row.old_disc, row.old_disc_total)
                                        };
                                        let new_d = if app.dialogs.numbering.enable_disc
                                            && app.dialogs.numbering.save_disc_total
                                        {
                                            format!("{}/{}", row.new_disc, row.new_disc_total)
                                        } else {
                                            row.new_disc.clone()
                                        };
                                        let tokens = rack_ui::theme_tokens(ui.ctx());
                                        ui.label(old_fmt);
                                        ui.label(
                                            egui::RichText::new(new_fmt)
                                                .monospace()
                                                .color(tokens.success),
                                        );
                                        ui.label(old_d);
                                        ui.label(
                                            egui::RichText::new(new_d)
                                                .monospace()
                                                .color(tokens.accent_text),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                    });
                },
            );

            ui.separator();
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui.button("Reset defaults").clicked() {
                    app.dialogs.numbering = NumberingOptions::default();
                }
                let can_apply = !previews.is_empty()
                    && (app.dialogs.numbering.enable_track || app.dialogs.numbering.enable_disc);
                if ui
                    .add_enabled(can_apply, egui::Button::new(s.btn_apply))
                    .clicked()
                {
                    should_apply = true;
                }
            });
        });

    if should_apply {
        let target_ids: Vec<u64> = app
            .ws
            .target_tracks_for_tool()
            .iter()
            .map(|t| t.id)
            .collect();
        let before = app.ws.capture_snapshots(&target_ids);
        let mut id_to_pos: HashMap<u64, usize> = HashMap::new();
        for (pos, id) in target_ids.iter().enumerate() {
            id_to_pos.insert(*id, pos);
        }
        let mut refs: Vec<(usize, &mut crate::core::model::Track)> = app
            .ws
            .tracks
            .iter_mut()
            .filter_map(|t| id_to_pos.get(&t.id).map(|&pos| (pos, t)))
            .collect();
        refs.sort_by_key(|(pos, _)| *pos);
        let mut ordered: Vec<&mut crate::core::model::Track> =
            refs.into_iter().map(|(_, t)| t).collect();
        let count = ordered.len();
        apply_track_numbering(&mut ordered, &app.dialogs.numbering);
        app.settings.numbering_options = app.dialogs.numbering.clone();
        app.ws.push_tag_history(s.hist_numbering, before, None);
        app.editor_sync_needed = true;
        app.ws.view_dirty = true;
        app.ws.sort_needed = true;
        app.status_message = format!("Numbered {count} track(s) (Ctrl+S to save).");
        app.maybe_auto_save();
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
