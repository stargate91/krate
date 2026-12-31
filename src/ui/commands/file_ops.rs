use std::path::PathBuf;

use crate::core::model::Track;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::{StripUndoJob, WorkerCommand};

use super::export::write_playlist_with_dialog;
use super::open_dialogs::file_dialog_in_last_dir;

impl KrateApp {
    pub fn save_playlist_quick(&mut self, selected_only: bool) {
        let tracks: Vec<&Track> = if selected_only {
            self.ws.selected_tracks_in_display_order()
        } else {
            self.ws
                .visible_indices
                .iter()
                .map(|&i| &self.ws.tracks[i])
                .collect()
        };
        write_playlist_with_dialog(
            &tracks,
            &self.dialogs.export.playlist_opts,
            self.settings.history.last_folder.as_deref(),
            &mut self.status_message,
        );
    }

    pub fn strip_all_tags_selected(&mut self) {
        let ids: Vec<u64> = self
            .ws
            .target_tracks_for_tool()
            .iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        self.pending_strip_ids = ids;
        if self.settings.messages.confirm_remove_tags {
            self.dialogs.active = ActiveDialog::ConfirmStripTags;
        } else {
            self.confirm_strip_all_tags();
        }
    }

    pub fn confirm_strip_all_tags(&mut self) {
        let ids = std::mem::take(&mut self.pending_strip_ids);
        self.dialogs.active = ActiveDialog::None;
        let jobs: Vec<StripUndoJob> = ids
            .iter()
            .filter_map(|id| {
                self.ws.track_by_id(*id).map(|tr| StripUndoJob {
                    track_id: *id,
                    path: tr.path.clone(),
                    before_tags: tr.original_tags.to_tag_data(),
                    before_covers: self.covers.cache.loaded.get(id).cloned(),
                })
            })
            .collect();
        if jobs.is_empty() {
            return;
        }
        let total = jobs.len();
        self.worker_status
            .begin_io("Stripping all tags...", total, true);
        self.status_message = format!("Stripping tags from {total} file(s)...");
        self.worker.send(WorkerCommand::StripAllTags {
            jobs,
            undo_db_path: self.persistence.db_path.clone(),
        });
    }

    pub fn copy_or_move_selected(&mut self, copy_only: bool) {
        let targets = self.ws.target_tracks_for_tool();
        let jobs: Vec<(u64, PathBuf)> = targets.iter().map(|t| (t.id, t.path.clone())).collect();
        if jobs.is_empty() {
            return;
        }
        let dlg = file_dialog_in_last_dir(self.settings.history.last_folder.as_deref());
        if let Some(dest_dir) = dlg.pick_folder() {
            let title = if copy_only {
                "Copying files..."
            } else {
                "Moving files..."
            };
            self.worker_status.begin_io(title, jobs.len(), true);
            self.worker.send(WorkerCommand::CopyOrMoveTracks {
                jobs,
                dest_dir,
                copy_only,
            });
        }
    }

    pub fn request_delete_selected(&mut self) {
        let ids: Vec<u64> = self
            .ws
            .selected_tracks_in_display_order()
            .iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        self.pending_delete_ids = ids;
        if self.settings.messages.confirm_delete_files {
            self.dialogs.active = ActiveDialog::ConfirmDelete;
        } else {
            self.confirm_delete_tracks();
        }
    }

    pub fn confirm_delete_tracks(&mut self) {
        let jobs: Vec<(u64, PathBuf)> = self
            .pending_delete_ids
            .iter()
            .filter_map(|id| self.ws.track_by_id(*id).map(|tr| (*id, tr.path.clone())))
            .collect();
        self.pending_delete_ids.clear();
        self.dialogs.active = ActiveDialog::None;
        if !jobs.is_empty() {
            self.worker_status
                .begin_io("Deleting files...", jobs.len(), true);
            self.worker.send(WorkerCommand::DeleteTracks { jobs });
        }
    }
}

