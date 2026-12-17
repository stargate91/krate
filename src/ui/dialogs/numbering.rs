use std::collections::HashMap;

use eframe::egui;

use crate::core::actions::{apply_track_numbering, preview_track_numbering};
use crate::ui::{ActiveDialog, KrateApp};

pub fn show_track_numbering(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;

    egui::Window::new(s.dlg_num_title)
        .open(&mut open)
        .default_width(560.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(s.dlg_num_start);
                ui.add(egui::DragValue::new(&mut app.dialogs.numbering.start_at).range(1..=999));
                ui.separator();
                ui.label(s.dlg_num_pad);
                ui.add(egui::DragValue::new(&mut app.dialogs.numbering.zero_pad).range(1..=4));
            });

            ui.checkbox(&mut app.dialogs.numbering.save_total, s.dlg_num_save_total);
            ui.checkbox(
                &mut app.dialogs.numbering.reset_per_folder,
                s.dlg_num_reset_folder,
            );
            ui.checkbox(
                &mut app.dialogs.numbering.reset_per_disc,
                s.dlg_num_reset_disc,
            );

            ui.separator();
            let targets = app.target_tracks_for_tool();
            let previews = preview_track_numbering(&targets, &app.dialogs.numbering);
            ui.label(format!("Live preview ({} tracks):", previews.len()));

            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                egui::Grid::new("numbering_preview_grid")
                    .striped(true)
                    .num_columns(3)
                    .show(ui, |ui| {
                        ui.strong(s.col_filename);
                        ui.strong(s.col_old);
                        ui.strong(s.col_new);
                        ui.end_row();
                        for row in previews.iter().take(200) {
                            ui.label(&row.file_name);
                            let old_fmt = if row.old_total.is_empty() {
                                row.old_track.clone()
                            } else {
                                format!("{}/{}", row.old_track, row.old_total)
                            };
                            let new_fmt = if app.dialogs.numbering.save_total {
                                format!("{}/{}", row.new_track, row.new_total)
                            } else {
                                row.new_track.clone()
                            };
                            ui.label(old_fmt);
                            ui.label(
                                egui::RichText::new(new_fmt)
                                    .monospace()
                                    .color(egui::Color32::from_rgb(100, 200, 130)),
                            );
                            ui.end_row();
                        }
                    });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!previews.is_empty(), egui::Button::new(s.btn_apply))
                    .clicked()
                {
                    should_apply = true;
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if should_apply {
        let target_ids: Vec<u64> = app
            .target_tracks_for_tool()
            .iter()
            .map(|t| t.id)
            .collect();
        let before = app.capture_snapshots(&target_ids);
        let mut id_to_pos: HashMap<u64, usize> = HashMap::new();
        for (pos, id) in target_ids.iter().enumerate() {
            id_to_pos.insert(*id, pos);
        }
        let mut refs: Vec<(usize, &mut crate::core::model::Track)> = app
            .tracks
            .iter_mut()
            .filter_map(|t| id_to_pos.get(&t.id).map(|&pos| (pos, t)))
            .collect();
        refs.sort_by_key(|(pos, _)| *pos);
        let mut ordered: Vec<&mut crate::core::model::Track> =
            refs.into_iter().map(|(_, t)| t).collect();
        let count = ordered.len();
        apply_track_numbering(&mut ordered, &app.dialogs.numbering);
        app.push_tag_history(s.hist_numbering, before, None);
        app.editor_sync_needed = true;
        app.view_dirty = true;
        app.sort_needed = true;
        app.status_message = format!("Numbered {count} track(s) (Ctrl+S to save).");
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
