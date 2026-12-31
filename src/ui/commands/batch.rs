use std::collections::HashSet;
use std::path::PathBuf;

use crate::core::actions::{
    ActionGroup, BatchAction, apply_batch_action, collect_directory_renames,
    collect_filename_renames,
};
use crate::core::cue::{apply_cue_sheet_to_tracks, parse_cue_sheet};
use crate::core::export::generate_playlists_per_folder;
use crate::core::model::Track;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

impl KrateApp {
    pub fn open_action_groups_dialog(&mut self) {
        self.dialogs.batch.error = None;
        self.dialogs.active = ActiveDialog::BatchActions;
    }

    pub fn open_quick_action_dialog(&mut self) {
        self.dialogs.batch.error = None;
        self.dialogs.active = ActiveDialog::QuickAction;
    }

    pub fn batch_generate_playlists_selected(&mut self) {
        let targets = self.ws.target_tracks_for_tool();
        if targets.is_empty() {
            return;
        }
        let pat = self.settings.patterns.playlist_batch_pattern.clone();
        let opts = self.dialogs.export.playlist_opts.clone();
        if let Err(e) = generate_playlists_per_folder(&targets, &pat, &opts) {
            self.status_message = e;
        } else {
            self.status_message = "Generated playlists per folder.".to_string();
        }
    }

    pub fn import_cue_tags_dialog(&mut self) {
        let mut dlg = rfd::FileDialog::new().add_filter("CUE Sheet", &["cue"]);
        if let Some(last) = &self.settings.history.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        let Some(cue_path) = dlg.pick_file() else {
            return;
        };
        let sheet = match parse_cue_sheet(&cue_path) {
            Ok(s) => s,
            Err(e) => {
                self.status_message = e;
                return;
            }
        };
        if sheet.tracks.is_empty() {
            self.status_message = "CUE sheet has no tracks.".to_string();
            return;
        }
        let targets: Vec<u64> = self
            .ws
            .target_tracks_for_tool()
            .iter()
            .map(|t| t.id)
            .collect();
        if targets.is_empty() {
            self.status_message = "Load audio files first before importing CUE tags.".to_string();
            return;
        }
        let before = self.capture_disk_before_for_ids(&targets);
        let applied = apply_cue_sheet_to_tracks(
            &mut self.ws.tracks,
            &self.ws.track_index_by_id,
            &targets,
            &sheet,
        );
        self.mark_tracks_mutated(true);
        self.status_message = format!("Imported CUE tags onto {applied} track(s).");
        self.commit_immediate_tag_changes("Import CUE tags", before, &targets);
    }

    fn apply_batch_step(
        &mut self,
        target_ids: &[u64],
        id_set: &HashSet<u64>,
        act: &BatchAction,
        action_label: &str,
    ) -> Result<usize, String> {
        match act {
            BatchAction::Cover(c_act) => {
                let cover_tracks: Vec<Track> = target_ids
                    .iter()
                    .filter_map(|id| self.ws.track_by_id(*id).cloned())
                    .collect();
                if !cover_tracks.is_empty() {
                    let before = self.capture_disk_before_for_tracks(&cover_tracks);
                    self.pending_cover_save_label = Some((action_label.to_string(), before));
                    self.worker_status
                        .begin_io(format!("{action_label}..."), cover_tracks.len(), false);
                    self.worker.send(WorkerCommand::RunCoverBatch {
                        tracks: cover_tracks,
                        action: c_act.clone(),
                    });
                }
                Ok(0)
            }
            _ => {
                let refs = self.ws.target_tracks_for_tool();
                let rename_jobs = collect_filename_renames(&refs, act)?;
                let dir_jobs = collect_directory_renames(&refs, act)?;
                let count = apply_batch_action(&mut self.ws.tracks, id_set, act)?;
                if !rename_jobs.is_empty() {
                    self.worker_status.renaming = true;
                    self.worker_status.begin_io(
                        "Renaming files...",
                        rename_jobs.len(),
                        true,
                    );
                    self.worker.send(WorkerCommand::RenameTracks {
                        jobs: rename_jobs,
                        prune_empty_dirs: self.settings.io.prune_empty_dirs_on_move,
                        move_companion_files: self.settings.io.move_companion_files_on_rename,
                        undo_db_path: self.persistence.db_path.clone(),
                        label: action_label.to_string(),
                    });
                }
                if !dir_jobs.is_empty() {
                    self.worker_status.renaming = true;
                    self.worker_status.begin_io(
                        "Renaming folders...",
                        dir_jobs.len(),
                        true,
                    );
                    self.worker
                        .send(WorkerCommand::RenameDirectories { jobs: dir_jobs });
                }
                Ok(count)
            }
        }
    }

    pub fn execute_single_batch_action(
        &mut self,
        action: &BatchAction,
        history_label: &str,
    ) -> Result<usize, String> {
        let target_ids: Vec<u64> = self
            .ws
            .target_tracks_for_tool()
            .iter()
            .map(|t| t.id)
            .collect();
        let id_set: HashSet<u64> = target_ids.iter().copied().collect();
        let rollback = self.ws.capture_snapshots(&target_ids);
        let before = self.capture_disk_before_for_ids(&target_ids);
        let count = match self.apply_batch_step(&target_ids, &id_set, action, history_label) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(error = %e, "Batch action failed; rolling back in-memory snapshots");
                self.ws.apply_snapshots(&rollback);
                return Err(e);
            }
        };
        self.mark_tracks_mutated(true);
        if count > 0 {
            self.commit_immediate_tag_changes(history_label, before, &target_ids);
        }
        if self.settings.messages.notify_after_actions {
            self.dialogs.info_notice = Some((
                "Action".to_string(),
                format!("{history_label}: {count} change(s) applied."),
            ));
            self.dialogs.active = crate::ui::ActiveDialog::InfoNotice;
        }
        Ok(count)
    }

    pub fn execute_action_groups(&mut self, groups: &[ActionGroup]) -> Result<usize, String> {
        let target_ids: Vec<u64> = self
            .ws
            .target_tracks_for_tool()
            .iter()
            .map(|t| t.id)
            .collect();
        let id_set: HashSet<u64> = target_ids.iter().copied().collect();
        let rollback = self.ws.capture_snapshots(&target_ids);
        let before = self.capture_disk_before_for_ids(&target_ids);
        let mut total_count = 0usize;
        let label = if groups.len() == 1 {
            format!("{} {}", self.strings().hist_action_group_prefix, groups[0].name)
        } else {
            format!("{} ({} groups)", self.strings().hist_action_group_prefix, groups.len())
        };

        for group in groups {
            for (step_idx, act) in group.actions.iter().enumerate() {
                if group.disabled_steps.contains(&step_idx) {
                    continue;
                }
                match self.apply_batch_step(&target_ids, &id_set, act, &label) {
                    Ok(c) => total_count += c,
                    Err(e) => {
                        tracing::warn!(group = %group.name, step_idx, error = %e, "Action group step failed; rolling back snapshots");
                        self.ws.apply_snapshots(&rollback);
                        return Err(e);
                    }
                }
            }
        }
        self.mark_tracks_mutated(true);
        self.commit_immediate_tag_changes(label.clone(), before, &target_ids);
        if self.settings.messages.notify_after_actions {
            self.dialogs.info_notice = Some((
                "Actions".to_string(),
                format!("{label}: {total_count} change(s) applied."),
            ));
            self.dialogs.active = crate::ui::ActiveDialog::InfoNotice;
        }
        Ok(total_count)
    }
}

