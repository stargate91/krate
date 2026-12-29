mod rename;
mod tag_convert;
mod tag_to_tag;

use std::path::PathBuf;

use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::FieldKey;
use crate::core::pattern::RenamePreview;
use crate::ui::KrateApp;
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::worker::WorkerCommand;

pub(super) type TagUpdate = (String, String, String);
pub(super) type ExtractedTrackUpdates = (u64, Vec<TagUpdate>);

pub use rename::{show_filename_to_filename, show_tag_to_filename};
pub use tag_convert::{show_filename_to_tag, show_text_to_tag};
pub use tag_to_tag::show_tag_to_tag;

pub(super) fn render_rename_preview_grid(
    ui: &mut egui::Ui,
    s: &Strings,
    id_salt: &str,
    max_height: f32,
    previews: &[RenamePreview],
) {
    let prev_w = ui.available_width();
    let prev_h = (ui.available_height() - 40.0).max(max_height);
    ui.allocate_ui_with_layout(
        egui::vec2(prev_w, prev_h),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let iw = ui.available_width();
                let ih = ui.available_height().max(140.0);
                ui.set_min_size(egui::vec2(iw, ih));
                krate_scroll_vertical_fill(ui, (id_salt, "rename_scroll"), ih, |ui| {
                    egui::Grid::new(id_salt)
                        .striped(true)
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.strong(s.dlg_t2f_old_name);
                            ui.strong(s.dlg_t2f_new_name);
                            ui.end_row();
                            for row in previews.iter().take(200) {
                                let tokens = rack_ui::theme_tokens(ui.ctx());
                                ui.label(&row.old_name);
                                if let Some(err) = &row.error {
                                    ui.label(
                                        egui::RichText::new(format!("{} ({err})", row.new_name))
                                            .color(tokens.danger),
                                    );
                                } else if row.changed {
                                    ui.label(
                                        egui::RichText::new(&row.new_name).color(tokens.success),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new(&row.new_name)
                                            .color(ui.visuals().weak_text_color()),
                                    );
                                }
                                ui.end_row();
                            }
                        });
                });
            });
        },
    );
}

pub(super) fn dispatch_rename_jobs(
    app: &mut KrateApp,
    previews: Vec<RenamePreview>,
    pattern_to_record: Option<String>,
    update_status: bool,
) {
    let jobs: Vec<(u64, PathBuf, String)> = previews
        .into_iter()
        .filter(|p| p.changed && p.error.is_none())
        .filter_map(|p| {
            app.ws
                .track_by_id(p.track_id)
                .map(|tr| (p.track_id, tr.path.clone(), p.new_name))
        })
        .collect();
    if !jobs.is_empty() {
        if let Some(pat) = pattern_to_record {
            app.settings.record_pattern_history(&pat);
        }
        app.worker_status.renaming = true;
        if update_status {
            app.status_message = format!("Renaming {} file(s)...", jobs.len());
        }
        app.worker.send(WorkerCommand::RenameTracks {
            jobs,
            prune_empty_dirs: app.settings.prune_empty_dirs_on_move,
            move_companion_files: app.settings.move_companion_files_on_rename,
        });
    }
}

pub(super) fn render_extracted_tag_preview_grid<'a>(
    ui: &mut egui::Ui,
    s: &Strings,
    id_salt: &str,
    max_height: f32,
    max_rows: usize,
    rows: impl Iterator<Item = (&'a str, bool, &'a [TagUpdate])>,
    resolve_field_label: bool,
) {
    let prev_w = ui.available_width();
    let prev_h = (ui.available_height() - 40.0).max(max_height);
    ui.allocate_ui_with_layout(
        egui::vec2(prev_w, prev_h),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let iw = ui.available_width();
                let ih = ui.available_height().max(140.0);
                ui.set_min_size(egui::vec2(iw, ih));
                krate_scroll_vertical_fill(ui, (id_salt, "f2t_scroll"), ih, |ui| {
                    egui::Grid::new(id_salt)
                        .striped(true)
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.strong(s.col_filename);
                            ui.strong(s.dlg_f2t_extracted);
                            ui.end_row();
                            for (file_name, matched, updates) in rows.take(max_rows) {
                                ui.label(file_name);
                                if matched {
                                    let summary: Vec<String> = updates
                                        .iter()
                                        .map(|(k, _, new_v)| {
                                            let lbl = if resolve_field_label {
                                                FieldKey::from_name(k)
                                                    .map(|fk| s.field_label(fk).to_string())
                                                    .unwrap_or_else(|| k.clone())
                                            } else {
                                                k.clone()
                                            };
                                            format!("{lbl}: \"{new_v}\"")
                                        })
                                        .collect();
                                    ui.label(
                                        egui::RichText::new(summary.join("  |  "))
                                            .color(rack_ui::theme_tokens(ui.ctx()).success),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new(s.dlg_f2t_no_match)
                                            .color(ui.visuals().weak_text_color()),
                                    );
                                }
                                ui.end_row();
                            }
                        });
                });
            });
        },
    );
}

pub(super) fn apply_extracted_tag_updates(
    app: &mut KrateApp,
    rows: Vec<ExtractedTrackUpdates>,
    hist_label: &str,
    status_verb: &str,
) {
    let matched_ids: Vec<u64> = rows.iter().map(|(id, _)| *id).collect();
    let before = app.ws.capture_snapshots(&matched_ids);
    let mut applied = 0usize;
    for (track_id, updates) in rows {
        if let Some(tr) = app.ws.track_by_id_mut(track_id) {
            for (field_name, _, new_val) in updates {
                tr.current_tags.set_any(&field_name, new_val);
            }
            applied += 1;
        }
    }
    app.ws.push_tag_history(hist_label, before, None);
    app.editor_sync_needed = true;
    app.ws.view_dirty = true;
    app.ws.sort_needed = true;
    app.status_message = format!("{status_verb} {applied} track(s).");
    app.maybe_auto_save();
}

