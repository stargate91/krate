use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::core::model::{FieldKey, HistoryPayload, Track};
use crate::ui::{InlineCellEdit, KrateApp};
use crate::worker::WorkerCommand;

impl KrateApp {
    pub fn undo(&mut self) {
        let s = self.strings();
        self.ws.flush_pending_coalesce();
        if let Some(entry) = self.ws.history.pop_undo() {
            let label = entry.label.clone();
            match entry.payload {
                HistoryPayload::Tags { before, .. } => {
                    self.ws.apply_snapshots(&before);
                    self.invalidate_selection_caches();
                }
                HistoryPayload::Rename { moves } => {
                    let jobs: Vec<(u64, PathBuf, PathBuf)> = moves
                        .into_iter()
                        .map(|(id, old_p, new_p)| (id, new_p, old_p))
                        .collect();
                    self.worker_status.renaming = true;
                    self.worker.send(WorkerCommand::MoveTracksExact {
                        jobs,
                        label: format!("{} {label}", s.undone_prefix),
                    });
                }
            }
            self.status_message = format!("{} {label}", s.undone_prefix);
        }
    }

    pub fn redo(&mut self) {
        let s = self.strings();
        self.ws.flush_pending_coalesce();
        if let Some(entry) = self.ws.history.pop_redo() {
            let label = entry.label.clone();
            match entry.payload {
                HistoryPayload::Tags { after, .. } => {
                    self.ws.apply_snapshots(&after);
                    self.invalidate_selection_caches();
                }
                HistoryPayload::Rename { moves } => {
                    self.worker_status.renaming = true;
                    self.worker.send(WorkerCommand::MoveTracksExact {
                        jobs: moves,
                        label: format!("{} {label}", s.redone_prefix),
                    });
                }
            }
            self.status_message = format!("{} {label}", s.redone_prefix);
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

    pub fn undo_remove_from_list(&mut self) {
        let Some(count) = self.ws.undo_remove_from_list() else {
            return;
        };
        self.editor.sync_needed = true;
        self.status_message = format!("Restored {count} file(s) to workspace list.");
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
                self.worker.send(WorkerCommand::RenameTracks {
                    jobs: vec![(edit.track_id, tr.path.clone(), new_name)],
                    prune_empty_dirs: false,
                    move_companion_files: false,
                });
            }
            return;
        }
        let before = self.ws.capture_snapshots(&[edit.track_id]);
        let Some(tr) = self.ws.track_by_id_mut(edit.track_id) else {
            tracing::warn!(track_id = edit.track_id, field = %edit.field_name, "Inline edit commit target track not found");
            return;
        };
        tr.current_tags.set_any(&edit.field_name, edit.buffer);
        let label = FieldKey::from_name(&edit.field_name)
            .map(|k| s.field_label(k).to_string())
            .unwrap_or_else(|| edit.field_name.clone());
        self.ws
            .push_tag_history(format!("{label} {}", s.hist_edit_suffix), before, None);
        self.editor.sync_needed = true;
        self.ws.view_dirty = true;
        self.ws.sort_needed = true;
        self.maybe_auto_save();
    }
}
