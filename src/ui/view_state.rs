use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::core::io::read_track_with_options;
use crate::core::library_db::{UndoStepKind, normalize_path_key};
use crate::core::model::{CoverEdit, FieldKey, Track};
use crate::ui::{ActiveDialog, InlineCellEdit, KrateApp, PendingSelectionAction};
use crate::worker::{RenameUndoMode, SaveUndoMode, WorkerCommand};

impl KrateApp {
    pub fn undo(&mut self) {
        self.apply_persistent_history(true);
    }

    pub fn redo(&mut self) {
        self.apply_persistent_history(false);
    }

    fn apply_persistent_history(&mut self, is_undo: bool) {
        if self.worker_status.is_blocking_io_active() {
            return;
        }
        let s = self.strings();
        let Some(ref db) = self.persistence.db else {
            return;
        };
        let step = match if is_undo {
            db.peek_undo_step()
        } else {
            db.peek_redo_step()
        } {
            Ok(Some(step)) => step,
            Ok(None) => return,
            Err(e) => {
                tracing::warn!(error = %e, is_undo, "Failed loading persistent undo/redo step");
                self.status_message = format!("History error: {e}");
                return;
            }
        };

        let prefix = if is_undo {
            s.undone_prefix
        } else {
            s.redone_prefix
        };
        let action_title = format!("{prefix}: {}", step.label);
        let new_cursor_id = if is_undo {
            step.prev_cursor_id
        } else {
            step.step_id
        };

        match step.kind {
            UndoStepKind::Tags => {
                let path_index: std::collections::HashMap<String, usize> = self
                    .ws
                    .tracks
                    .iter()
                    .enumerate()
                    .map(|(i, t)| (normalize_path_key(&t.path), i))
                    .collect();

                let mut tracks_to_write = Vec::with_capacity(step.tag_items.len());
                for item in &step.tag_items {
                    let target_tags = if is_undo {
                        &item.before_tags
                    } else {
                        &item.after_tags
                    };
                    let target_covers = if is_undo {
                        &item.before_covers
                    } else {
                        &item.after_covers
                    };

                    let mut tr_opt = path_index
                        .get(&normalize_path_key(&item.path))
                        .map(|&idx| self.ws.tracks[idx].clone());
                    if tr_opt.is_none() && item.path.exists() {
                        let read_opts = crate::core::io::ReadOptions {
                            tag_config: self.settings.io.tag_config.clone(),
                            field_mappings: self.settings.io.field_mappings.clone(),
                            list_chapters_as_files: self.settings.io.list_chapters_as_files,
                        };
                        if let Ok(loaded) = read_track_with_options(&item.path, 0, &read_opts) {
                            tr_opt = Some(loaded);
                        }
                    }
                    let Some(mut tr) = tr_opt else {
                        continue;
                    };
                    tr.current_tags = target_tags.clone().into();
                    if let Some(covs) = target_covers {
                        tr.cover_edit = CoverEdit::Modified(covs.clone());
                    } else {
                        tr.cover_edit = CoverEdit::Unchanged {
                            cover_count: tr.original_cover_count,
                        };
                    }
                    tracks_to_write.push(tr);
                }

                if tracks_to_write.is_empty() {
                    let _ = db.set_undo_cursor(new_cursor_id);
                    if let Ok((u, r)) = db.undo_redo_labels() {
                        self.undo_label = u;
                        self.redo_label = r;
                    }
                    self.status_message = format!("{action_title} (no matching files on disk).");
                    return;
                }

                self.dispatch_save_tracks_with_undo(
                    tracks_to_write,
                    SaveUndoMode::ApplyUndo {
                        step_id: step.step_id,
                        new_cursor_id,
                        is_redo: !is_undo,
                    },
                    &format!("{action_title}..."),
                );
                self.status_message = action_title;
            }
            UndoStepKind::Rename => {
                let path_index: std::collections::HashMap<String, u64> = self
                    .ws
                    .tracks
                    .iter()
                    .map(|t| (normalize_path_key(&t.path), t.id))
                    .collect();

                let jobs: Vec<(u64, PathBuf, PathBuf)> = step
                    .rename_items
                    .into_iter()
                    .map(|item| {
                        let (from, to) = if is_undo {
                            (item.new_path, item.old_path)
                        } else {
                            (item.old_path, item.new_path)
                        };
                        let id = path_index
                            .get(&normalize_path_key(&from))
                            .copied()
                            .unwrap_or(0);
                        (id, from, to)
                    })
                    .collect();
                if jobs.is_empty() {
                    return;
                }
                let total = jobs.len();
                self.worker_status.renaming = true;
                self.worker_status
                    .begin_io(format!("{action_title}..."), total, true);
                self.worker.send(WorkerCommand::MoveTracksExact {
                    jobs,
                    label: action_title.clone(),
                    undo_db_path: self.persistence.db_path.clone(),
                    undo_mode: RenameUndoMode::ApplyUndo { new_cursor_id },
                });
                self.status_message = action_title;
            }
        }
    }

    pub fn request_selection_action(&mut self, action: PendingSelectionAction) {
        if self.ws.dirty_count() > 0 && !self.worker_status.is_blocking_io_active() {
            if self.settings.io.auto_save_on_selection_change {
                self.pending_after_save_action = Some(action);
                self.save_dirty_tracks(false);
            } else if !self.settings.messages.confirm_unsaved_changes {
                self.discard_unsaved_tag_panel_edits();
                self.execute_pending_selection_action(action);
            } else {
                self.pending_selection_action = Some(action);
                self.dialogs.active = ActiveDialog::PromptSaveTagPanel;
            }
        } else {
            self.execute_pending_selection_action(action);
        }
    }

    pub fn execute_pending_selection_action(&mut self, action: PendingSelectionAction) {
        match action {
            PendingSelectionAction::SelectRow {
                vis_idx,
                track_id,
                ctrl,
                shift,
            } => {
                self.ws
                    .select_row_with_modifiers(vis_idx, track_id, ctrl, shift);
                self.invalidate_selection_caches();
                self.ensure_selected_covers_loaded();
            }
            PendingSelectionAction::StepArrow { delta, shift } => {
                if self.ws.step_selection_by(delta, shift).is_some() {
                    self.table.clear_cell_arm();
                    self.invalidate_selection_caches();
                    self.ensure_selected_covers_loaded();
                }
            }
            PendingSelectionAction::DoubleClick { track_id } => {
                self.table.reset_for_double_click();
                self.ws.selected_ids.clear();
                self.ws.selected_ids.insert(track_id);
                self.invalidate_selection_caches();
                self.ensure_selected_covers_loaded();
                self.open_selected_in_player();
            }
        }
    }

    pub fn on_selection_changed(&mut self, prev_selected: &HashSet<u64>) {
        if !self.settings.io.auto_save_on_selection_change || self.worker_status.saving {
            return;
        }
        let left_dirty: Vec<Track> = prev_selected
            .iter()
            .filter(|id| !self.ws.selected_ids.contains(id))
            .filter_map(|id| self.ws.track_by_id(*id))
            .filter(|t| t.is_dirty())
            .cloned()
            .collect();
        if !left_dirty.is_empty() {
            self.dispatch_save_tracks(left_dirty);
        }
    }

    pub fn remove_selected_from_list(&mut self) {
        let count = self.ws.remove_selected_from_list();
        if count == 0 {
            return;
        }
        self.editor.sync_needed = true;
        self.status_message = format!("Removed {count} file(s) from workspace list.");
    }

    pub fn start_inline_edit(&mut self, track_id: u64, field_name: &str) {
        let Some(tr) = self.ws.track_by_id(track_id) else {
            tracing::warn!(track_id, field = %field_name, "Inline edit target track not found");
            return;
        };
        let norm = field_name.trim().to_ascii_uppercase();
        let buffer = if norm == "_FILENAME" {
            tr.file_name.clone()
        } else {
            tr.current_tags.get_any(&norm)
        };
        self.table.inline_edit = Some(InlineCellEdit {
            track_id,
            buffer,
            field_name: norm,
            just_started: true,
        });
    }

    pub fn commit_inline_edit(&mut self) {
        self.ws.flush_pending_coalesce();
        let Some(edit) = self.table.inline_edit.take() else {
            return;
        };
        let s = self.strings();
        if edit.field_name == "_FILENAME" {
            let Some(tr) = self.ws.track_by_id(edit.track_id) else {
                tracing::warn!(track_id = edit.track_id, "Inline rename target track not found");
                return;
            };
            let mut new_name = edit.buffer.trim().to_string();
            if new_name.is_empty() {
                self.status_message = "Filename cannot be empty.".to_string();
                return;
            }
            if Path::new(&new_name).extension().is_none()
                && let Some(orig_ext) = tr.path.extension().and_then(|e| e.to_str())
            {
                new_name.push('.');
                new_name.push_str(orig_ext);
            }
            if new_name != tr.file_name {
                self.worker_status.renaming = true;
                self.worker_status.begin_io("Renaming file...", 1, false);
                self.worker.send(WorkerCommand::RenameTracks {
                    jobs: vec![(edit.track_id, tr.path.clone(), new_name)],
                    prune_empty_dirs: false,
                    move_companion_files: false,
                    undo_db_path: self.persistence.db_path.clone(),
                    label: "Filename rename".to_string(),
                });
            }
            return;
        }
        let before = self.capture_disk_before_for_ids(&[edit.track_id]);
        let changed = {
            let Some(tr) = self.ws.track_by_id_mut(edit.track_id) else {
                tracing::warn!(track_id = edit.track_id, field = %edit.field_name, "Inline edit commit target track not found");
                return;
            };
            let prev_val = tr.current_tags.get_any(&edit.field_name);
            if prev_val == edit.buffer {
                false
            } else {
                tr.current_tags.set_any(&edit.field_name, edit.buffer);
                true
            }
        };
        if !changed {
            return;
        }
        let edited_field = edit.field_name.clone();
        let edited_track_id = edit.track_id;
        let label = FieldKey::from_name(&edit.field_name)
            .map(|k| s.field_label(k).to_string())
            .unwrap_or_else(|| edit.field_name.clone());
        let hist_label = format!("{label} {}", s.hist_edit_suffix);
        self.mark_tracks_mutated(true);
        self.commit_immediate_tag_changes(hist_label, before, &[edited_track_id]);
        if self.settings.general.auto_select_next_on_inline_edit
            && let Some(vis_pos) = self
                .ws
                .visible_indices
                .iter()
                .position(|&ti| self.ws.tracks[ti].id == edited_track_id)
            && vis_pos + 1 < self.ws.visible_indices.len()
        {
            let next_id = self.ws.tracks[self.ws.visible_indices[vis_pos + 1]].id;
            self.ws.selected_ids.clear();
            self.ws.selected_ids.insert(next_id);
            self.ws.selection_anchor_vis_idx = Some(vis_pos + 1);
            self.invalidate_selection_caches();
            let _ = edited_field;
        }
    }
}
