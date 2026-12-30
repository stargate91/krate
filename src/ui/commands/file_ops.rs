use std::path::PathBuf;

use crate::core::export::render_playlist_bytes;
use crate::core::model::Track;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use super::open_dialogs::file_dialog_in_last_dir;

impl KrateApp {
    pub fn optimize_flac_selected(&mut self) {
        let paths: Vec<PathBuf> = self
            .ws
            .target_tracks_for_tool()
            .into_iter()
            .filter(|t| {
                t.path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("flac"))
            })
            .map(|t| t.path.clone())
            .collect();
        if paths.is_empty() {
            self.status_message = "No FLAC files selected to optimize.".to_string();
            return;
        }
        self.status_message = format!("Optimizing {} FLAC file(s)...", paths.len());
        self.worker.send(WorkerCommand::OptimizeFlac { paths });
    }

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
        if tracks.is_empty() {
            return;
        }
        let opts = &self.dialogs.export.playlist_opts;
        let ext = opts.format.ext();
        let dlg = file_dialog_in_last_dir(self.settings.last_folder.as_deref())
            .set_file_name(format!("playlist.{ext}"))
            .add_filter("Playlist", &[ext, "m3u8", "m3u", "pls"]);
        let Some(dest) = dlg.save_file() else {
            return;
        };
        let bytes = render_playlist_bytes(&tracks, &dest, opts);
        match std::fs::write(&dest, bytes) {
            Ok(()) => {
                self.status_message =
                    format!("Playlist saved ({} track(s)): {}", tracks.len(), dest.display());
            }
            Err(e) => {
                tracing::warn!(path = %dest.display(), error = %e, "Failed writing playlist file");
                self.status_message = format!("Playlist save failed: {e}");
            }
        }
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
        self.dialogs.active = ActiveDialog::ConfirmStripTags;
    }

    pub fn confirm_strip_all_tags(&mut self) {
        let ids = std::mem::take(&mut self.pending_strip_ids);
        self.dialogs.active = ActiveDialog::None;
        let jobs: Vec<(u64, PathBuf)> = ids
            .iter()
            .filter_map(|id| self.ws.track_by_id(*id).map(|tr| (*id, tr.path.clone())))
            .collect();
        if jobs.is_empty() {
            return;
        }
        self.status_message = format!("Stripping tags from {} file(s)...", jobs.len());
        self.worker.send(WorkerCommand::StripAllTags { jobs });
    }

    pub fn copy_or_move_selected(&mut self, copy_only: bool) {
        let targets = self.ws.target_tracks_for_tool();
        let jobs: Vec<(u64, PathBuf)> = targets.iter().map(|t| (t.id, t.path.clone())).collect();
        if jobs.is_empty() {
            return;
        }
        let dlg = file_dialog_in_last_dir(self.settings.last_folder.as_deref());
        if let Some(dest_dir) = dlg.pick_folder() {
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
        self.dialogs.active = ActiveDialog::ConfirmDelete;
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
            self.worker.send(WorkerCommand::DeleteTracks { jobs });
        }
    }
}

