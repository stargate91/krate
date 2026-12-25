mod actions;
mod config;
mod covers;
mod online;
mod tags;
mod workspace;

use std::collections::HashSet;
use std::path::PathBuf;

use crate::core::actions::{
    ActionGroup, BatchAction, apply_batch_action, collect_directory_renames,
    collect_filename_renames,
};
use crate::core::cue::{apply_cue_sheet_to_tracks, parse_cue_sheet};
use crate::core::export::generate_playlists_per_folder;
use crate::core::model::Track;
use crate::ui::{KrateApp, split_command_args};
use crate::worker::WorkerCommand;

impl KrateApp {
    pub fn batch_generate_playlists_selected(&mut self) {
        let targets = self.ws.target_tracks_for_tool();
        if targets.is_empty() {
            return;
        }
        let pat = self.settings.playlist_batch_pattern.clone();
        let opts = self.dialogs.export.playlist_opts.clone();
        if let Err(e) = generate_playlists_per_folder(&targets, &pat, &opts) {
            self.status_message = e;
        } else {
            self.status_message = "Generated playlists per folder.".to_string();
        }
    }

    pub fn import_cue_tags_dialog(&mut self) {
        let mut dlg = rfd::FileDialog::new().add_filter("CUE Sheet", &["cue"]);
        if let Some(last) = &self.settings.last_folder {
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
        let before = self.ws.capture_snapshots(&targets);
        let applied = apply_cue_sheet_to_tracks(
            &mut self.ws.tracks,
            &self.ws.track_index_by_id,
            &targets,
            &sheet,
        );
        self.ws.push_tag_history("Import CUE tags", before, None);
        self.editor_sync_needed = true;
        self.ws.view_dirty = true;
        self.ws.sort_needed = true;
        self.status_message = format!("Imported CUE tags onto {applied} track(s).");
        self.maybe_auto_save();
    }

    fn apply_batch_step(
        &mut self,
        target_ids: &[u64],
        id_set: &HashSet<u64>,
        act: &BatchAction,
    ) -> Result<usize, String> {
        match act {
            BatchAction::Cover(c_act) => {
                let cover_tracks: Vec<Track> = target_ids
                    .iter()
                    .filter_map(|id| self.ws.track_by_id(*id).cloned())
                    .collect();
                if !cover_tracks.is_empty() {
                    self.worker.send(WorkerCommand::RunCoverBatch {
                        tracks: cover_tracks,
                        action: c_act.clone(),
                    });
                }
                Ok(0)
            }
            _ => {
                let refs = self.ws.target_tracks_for_tool();
                let rename_jobs = collect_filename_renames(&refs, act).unwrap_or_default();
                let dir_jobs = collect_directory_renames(&refs, act).unwrap_or_default();
                let count = apply_batch_action(&mut self.ws.tracks, id_set, act)?;
                if !rename_jobs.is_empty() {
                    self.worker_status.renaming = true;
                    self.worker.send(WorkerCommand::RenameTracks {
                        jobs: rename_jobs,
                        prune_empty_dirs: self.settings.prune_empty_dirs_on_move,
                        move_companion_files: self.settings.move_companion_files_on_rename,
                    });
                }
                if !dir_jobs.is_empty() {
                    self.worker_status.renaming = true;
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
        let before = self.ws.capture_snapshots(&target_ids);
        let count = self.apply_batch_step(&target_ids, &id_set, action)?;
        if count > 0 {
            self.ws.push_tag_history(history_label, before, None);
        }
        self.editor_sync_needed = true;
        self.ws.view_dirty = true;
        self.ws.sort_needed = true;
        self.maybe_auto_save();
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
        let before = self.ws.capture_snapshots(&target_ids);
        let mut total_count = 0usize;

        for group in groups {
            for (step_idx, act) in group.actions.iter().enumerate() {
                if group.disabled_steps.contains(&step_idx) {
                    continue;
                }
                total_count += self.apply_batch_step(&target_ids, &id_set, act)?;
            }
        }
        let label = if groups.len() == 1 {
            format!("{} {}", self.strings().hist_action_group_prefix, groups[0].name)
        } else {
            format!("{} ({} groups)", self.strings().hist_action_group_prefix, groups.len())
        };
        self.ws.push_tag_history(label, before, None);
        self.editor_sync_needed = true;
        self.ws.view_dirty = true;
        self.ws.sort_needed = true;
        self.maybe_auto_save();
        Ok(total_count)
    }

    pub fn launch_external_tool(&mut self, idx: usize) {
        let Some(tool) = self.settings.external_tools.get(idx).cloned() else {
            return;
        };
        let targets: Vec<&Track> = if tool.for_all_selected {
            self.ws.selected_tracks_in_display_order()
        } else {
            self.ws
                .selected_tracks_in_display_order()
                .into_iter()
                .take(1)
                .collect()
        };
        if targets.is_empty() {
            self.status_message = "Select at least one track to run an external tool.".to_string();
            return;
        }
        let mut launched = 0usize;
        for (i, tr) in targets.iter().enumerate() {
            let expanded = crate::core::pattern::format_track_template(
                tr,
                i + 1,
                targets.len(),
                &tool.args_template,
                false,
            );
            let args = split_command_args(&expanded);
            let mut cmd = std::process::Command::new(&tool.executable);
            if args.is_empty() {
                cmd.arg(&tr.path);
            } else {
                cmd.args(&args);
            }
            if cmd.spawn().is_ok() {
                launched += 1;
            }
        }
        self.status_message = if launched > 0 {
            format!("Launched '{}' for {launched} track(s).", tool.name)
        } else {
            format!("Failed to launch '{}'.", tool.executable)
        };
    }

    pub fn preview_selected_internally(&mut self) {
        let s = self.strings();
        let target = self
            .ws
            .visible_indices
            .iter()
            .map(|&i| &self.ws.tracks[i])
            .find(|t| self.ws.selected_ids.contains(&t.id))
            .cloned();

        if let Some(track) = target {
            let label = if track.current_tags.title.is_empty() {
                track.file_name.clone()
            } else if track.current_tags.artist.is_empty() {
                track.current_tags.title.clone()
            } else {
                format!("{} - {}", track.current_tags.artist, track.current_tags.title)
            };
            match self
                .player
                .play(&track.path, label.clone(), track.properties.duration_secs)
            {
                Ok(()) => {
                    self.status_message = format!("{} {label}", s.previewing_prefix);
                }
                Err(err) => {
                    self.status_message = err;
                }
            }
        }
    }

    pub fn open_selected_in_player(&mut self) {
        let s = self.strings();
        let target = self
            .ws
            .visible_indices
            .iter()
            .map(|&i| &self.ws.tracks[i])
            .find(|t| self.ws.selected_ids.contains(&t.id));

        if let Some(track) = target {
            if let Err(e) = open::that(&track.path) {
                self.status_message = format!("{} {e}", s.open_player_err_prefix);
            } else {
                self.status_message = format!("{} {}", s.opened_player_prefix, track.file_name);
            }
        }
    }
}

