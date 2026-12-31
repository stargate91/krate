mod rename;
mod tag_convert;
mod tag_to_tag;

use std::path::PathBuf;

use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::FieldKey;
use crate::core::pattern::{
    ParsedAnyTagPreview, RenamePreview, TagToTagPreviewRow, TextTagPreview,
};
use crate::ui::KrateApp;
use crate::ui::dialogs::{PreviewCache, dialog_bottom_panel, dialog_scroll_box, dialog_window};
use crate::worker::WorkerCommand;

pub(super) type TagUpdate = (String, String, String);
pub(super) type ExtractedTrackUpdates = (u64, Vec<TagUpdate>);

type CharReplaceRules = Vec<(String, String)>;
type RenamePreviewResult = Result<Vec<RenamePreview>, String>;

#[derive(Default)]
pub struct PatternDialogsState {
    pub text_to_tag_content: String,
    pub text_source_is_file: bool,
    pub preview_expanded: bool,
    pub active_id: &'static str,
    pub t2f_preview: PreviewCache<(u64, String, bool, CharReplaceRules), Vec<RenamePreview>>,
    pub f2f_preview: PreviewCache<(u64, String, String, CharReplaceRules), RenamePreviewResult>,
    pub f2t_preview: PreviewCache<(u64, String), Result<Vec<ParsedAnyTagPreview>, String>>,
    pub text2tag_preview: PreviewCache<(u64, String, String), Result<Vec<TextTagPreview>, String>>,
    pub t2t_preview: PreviewCache<(u64, String, String, CharReplaceRules), Vec<TagToTagPreviewRow>>,
}

impl PatternDialogsState {
    pub(super) fn sync_active(&mut self, id: &'static str) {
        if self.active_id != id {
            self.active_id = id;
            self.preview_expanded = false;
        }
    }
}

pub(super) struct PatternFooterOutcome {
    pub ok_clicked: bool,
    pub cancel_clicked: bool,
}

pub(super) fn render_pattern_footer(
    ui: &mut egui::Ui,
    s: &Strings,
    expanded: &mut bool,
    ok_enabled: bool,
    ok_label: &str,
) -> PatternFooterOutcome {
    let mut out = PatternFooterOutcome {
        ok_clicked: false,
        cancel_clicked: false,
    };
    ui.horizontal(|ui| {
        let preview_label = if *expanded {
            "Preview ▴"
        } else {
            "Preview ▾"
        };
        if ui.button(preview_label).clicked() {
            *expanded = !*expanded;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(s.btn_close).clicked() {
                out.cancel_clicked = true;
            }
            if ui
                .add_enabled(ok_enabled, egui::Button::new(ok_label))
                .clicked()
            {
                out.ok_clicked = true;
            }
        });
    });
    out
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_pattern_dialog_window(
    ctx: &egui::Context,
    id_base: &str,
    title: &str,
    open: &mut bool,
    expanded: bool,
    compact_w: f32,
    expanded_size: [f32; 2],
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    if expanded {
        dialog_window(
            ctx,
            &format!("{id_base}_expanded"),
            title,
            open,
            expanded_size,
            [520.0, 320.0],
        )
        .show(ctx, add_contents);
    } else {
        let screen = ctx.content_rect();
        let w = compact_w.min(screen.width() * 0.92);
        let default_pos = egui::pos2(screen.center().x - w * 0.5, screen.center().y - 110.0);
        egui::Window::new(title)
            .id(egui::Id::unique(&format!("{id_base}_compact")))
            .open(open)
            .default_pos(default_pos)
            .auto_sized()
            .collapsible(false)
            .show(ctx, |ui| {
                ui.set_min_width(w);
                ui.set_max_width(w);
                add_contents(ui);
            });
    }
}

pub(super) fn render_pattern_footer_docked(
    ui: &mut egui::Ui,
    footer_id: &str,
    s: &Strings,
    expanded: &mut bool,
    ok_enabled: bool,
    ok_label: &str,
) -> PatternFooterOutcome {
    let mut out = PatternFooterOutcome {
        ok_clicked: false,
        cancel_clicked: false,
    };
    if *expanded {
        dialog_bottom_panel(ui, footer_id, |ui| {
            out = render_pattern_footer(ui, s, expanded, ok_enabled, ok_label);
        });
    } else {
        ui.add_space(6.0);
        ui.separator();
        out = render_pattern_footer(ui, s, expanded, ok_enabled, ok_label);
    }
    out
}

pub use rename::{show_filename_to_filename, show_tag_to_filename};
pub use tag_convert::{show_filename_to_tag, show_text_to_tag};
pub use tag_to_tag::show_tag_to_tag;

pub(super) fn render_rename_preview_grid(
    ui: &mut egui::Ui,
    s: &Strings,
    id_salt: &str,
    previews: &[RenamePreview],
) {
    dialog_scroll_box(ui, &format!("{id_salt}_rename_scroll"), |ui| {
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
                        ui.label(egui::RichText::new(&row.new_name).color(tokens.success));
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
        let total = jobs.len();
        if let Some(pat) = pattern_to_record {
            app.settings.record_pattern_history(&pat);
        }
        app.worker_status.renaming = true;
        app.worker_status
            .begin_io("Renaming files...", total, true);
        if update_status {
            app.status_message = format!("Renaming {total} file(s)...");
        }
        app.worker.send(WorkerCommand::RenameTracks {
            jobs,
            prune_empty_dirs: app.settings.io.prune_empty_dirs_on_move,
            move_companion_files: app.settings.io.move_companion_files_on_rename,
            undo_db_path: app.persistence.db_path.clone(),
            label: "Rename files".to_string(),
        });
    }
}

pub(super) fn render_extracted_tag_preview_grid<'a>(
    ui: &mut egui::Ui,
    s: &Strings,
    id_salt: &str,
    max_rows: usize,
    rows: impl Iterator<Item = (&'a str, bool, &'a [TagUpdate])>,
    resolve_field_label: bool,
) {
    dialog_scroll_box(ui, &format!("{id_salt}_f2t_scroll"), |ui| {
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
}

pub(super) fn apply_extracted_tag_updates(
    app: &mut KrateApp,
    rows: Vec<ExtractedTrackUpdates>,
    hist_label: &str,
    status_verb: &str,
) {
    let matched_ids: Vec<u64> = rows.iter().map(|(id, _)| *id).collect();
    let before = app.capture_disk_before_for_ids(&matched_ids);
    let mut applied = 0usize;
    for (track_id, updates) in rows {
        if let Some(tr) = app.ws.track_by_id_mut(track_id) {
            for (field_name, _, new_val) in updates {
                tr.current_tags.set_any(&field_name, new_val);
            }
            applied += 1;
        }
    }
    app.editor.sync_needed = true;
    app.ws.view_dirty = true;
    app.ws.sort_needed = true;
    app.status_message = format!("{status_verb} {applied} track(s).");
    app.commit_immediate_tag_changes(hist_label, before, &matched_ids);
}

