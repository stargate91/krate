use std::path::PathBuf;

use crate::core::export::{parse_playlist_or_cue_paths, render_playlist_bytes};
use crate::core::io::{ReadOptions, SaveOptions};
use crate::core::model::Track;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::{LibraryScanOptions, WorkerCommand};

impl KrateApp {
    pub fn open_folder_dialog(&mut self, append: bool) {
        let mut dlg = rfd::FileDialog::new();
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(folder) = dlg.pick_folder() {
            self.settings.last_folder = Some(folder.display().to_string());
            self.settings.record_recent_folder(&folder);
            self.scan_paths(vec![folder], append);
        }
    }

    pub fn open_playlist_dialog(&mut self, append: bool) {
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Playlists & CUE", &["m3u", "m3u8", "pls", "cue"]);
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(pl_path) = dlg.pick_file() {
            match parse_playlist_or_cue_paths(&pl_path) {
                Ok(paths) if !paths.is_empty() => {
                    if let Some(parent) = pl_path.parent() {
                        self.settings.last_folder = Some(parent.display().to_string());
                    }
                    self.scan_paths_with_order(paths, append, true);
                }
                Ok(_) => {
                    self.status_message = "Playlist / CUE contains no audio entries.".to_string();
                }
                Err(e) => {
                    tracing::warn!(path = %pl_path.display(), error = %e, "Failed to open playlist or CUE sheet");
                    self.status_message = e;
                }
            }
        }
    }

    pub fn open_files_dialog(&mut self, append: bool) {
        let mut dlg = rfd::FileDialog::new().add_filter(
            "Audio",
            &[
                "mp3", "mp2", "mp1", "flac", "ogg", "oga", "opus", "m4a", "m4b", "m4p", "m4v",
                "mp4", "aac", "wav", "aiff", "aif", "aifc", "wma", "asf", "mka", "mkv", "webm",
                "wv", "mpc", "ape", "spx", "dsf", "dff", "tak", "tta", "ofr", "ofs",
            ],
        );
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(files) = dlg.pick_files()
            && !files.is_empty()
        {
            if let Some(parent) = files[0].parent() {
                self.settings.last_folder = Some(parent.display().to_string());
            }
            self.scan_paths(files, append);
        }
    }

    pub fn scan_paths(&mut self, paths: Vec<PathBuf>, append: bool) {
        self.scan_paths_with_order(paths, append, false);
    }

    pub fn scan_paths_with_order(
        &mut self,
        paths: Vec<PathBuf>,
        append: bool,
        preserve_order: bool,
    ) {
        if paths.is_empty() {
            return;
        }
        if !append && !self.ws.tracks.is_empty() {
            self.sync_tag_drafts_to_db();
        }
        if preserve_order {
            self.ws.manual_order_mode = true;
        } else if !append {
            self.ws.manual_order_mode = false;
        }
        if append {
            for p in &paths {
                if !self.last_scan_paths.contains(p) {
                    self.last_scan_paths.push(p.clone());
                }
            }
        } else {
            self.last_scan_paths = paths.clone();
        }
        self.worker.send(WorkerCommand::ScanPaths {
            paths,
            append,
            recursive: self.settings.scan_subdirectories,
            options: ReadOptions {
                tag_config: self.settings.tag_config.clone(),
                field_mappings: self.settings.field_mappings.clone(),
                list_chapters_as_files: self.settings.list_chapters_as_files,
            },
            library: LibraryScanOptions {
                enabled: self.settings.library_enabled,
                include_dirs: self.settings.library_include_dirs.clone(),
                db_path: self
                    .settings
                    .library_enabled
                    .then(crate::core::platform::default_library_db_path),
            },
        });
    }

    pub fn refresh_workspace(&mut self) {
        if !self.last_scan_paths.is_empty() {
            let paths = self.last_scan_paths.clone();
            self.scan_paths(paths, false);
        } else if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                self.scan_paths(vec![p], false);
            }
        }
    }

    pub fn save_dirty_tracks(&mut self, only_selected: bool) {
        let s = self.strings();
        let to_save: Vec<Track> = self
            .ws
            .tracks
            .iter()
            .filter(|t| t.is_dirty() && (!only_selected || self.ws.selected_ids.contains(&t.id)))
            .cloned()
            .collect();

        if to_save.is_empty() {
            self.status_message = s.no_modified_to_save.to_string();
            return;
        }

        self.dispatch_save_tracks(to_save);
    }

    pub fn force_rewrite_selected_tracks(&mut self) {
        let to_save: Vec<Track> = self
            .ws
            .target_tracks_for_tool()
            .into_iter()
            .cloned()
            .collect();
        if to_save.is_empty() {
            return;
        }
        self.dispatch_save_tracks(to_save);
    }

    pub fn maybe_auto_save(&mut self) {
        if self.settings.auto_save_on_batch
            && !self.worker_status.saving
            && self.ws.dirty_count() > 0
        {
            self.save_dirty_tracks(false);
        }
    }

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

    pub(in crate::ui) fn dispatch_save_tracks(&mut self, to_save: Vec<Track>) {
        let s = self.strings();
        let id3v1_trunc_count = if self.settings.tag_config.write.id3v1 {
            to_save
                .iter()
                .filter(|t| !crate::core::io::id3v1_truncation_warnings(t).is_empty())
                .count()
        } else {
            0
        };
        self.worker_status.saving = true;
        self.worker_status.save_done = 0;
        self.worker_status.save_total = to_save.len();
        self.status_message = if id3v1_trunc_count > 0 {
            format!(
                "{} {} (ID3v1 >30 chars truncated on {id3v1_trunc_count} file(s))",
                to_save.len(),
                s.saving_progress_suffix
            )
        } else {
            format!("{} {}", to_save.len(), s.saving_progress_suffix)
        };
        self.worker.send(WorkerCommand::SaveTracks {
            tracks: to_save,
            options: SaveOptions {
                remove_others: self.settings.tag_config.remove.id3v1
                    && self.settings.tag_config.remove.ape,
                tag_config: self.settings.tag_config.clone(),
                preserve_mtime: self.settings.preserve_mtime,
                field_mappings: self.settings.field_mappings.clone(),
            },
            library_db_path: self
                .settings
                .library_enabled
                .then(crate::core::platform::default_library_db_path),
        });
    }

    pub fn open_favorite_directory(&mut self) {
        if let Some(fav) = self.settings.favorite_directory.clone() {
            let p = PathBuf::from(&fav);
            if p.is_dir() {
                self.settings.last_folder = Some(fav);
                self.settings.record_recent_folder(&p);
                self.scan_paths(vec![p], false);
                return;
            }
            self.status_message = format!("Favorite directory missing: {fav}. Pick a new folder.");
        }
        let mut dlg = rfd::FileDialog::new();
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(folder) = dlg.pick_folder() {
            let s = folder.display().to_string();
            self.settings.favorite_directory = Some(s.clone());
            self.settings.last_folder = Some(s);
            self.settings.record_recent_folder(&folder);
            self.scan_paths(vec![folder], false);
        }
    }

    pub fn set_current_folder_as_favorite(&mut self) {
        let dir = self
            .ws
            .selected_tracks_in_display_order()
            .first()
            .and_then(|t| t.path.parent().map(|p| p.display().to_string()))
            .or_else(|| self.settings.last_folder.clone());
        if let Some(d) = dir {
            self.settings.favorite_directory = Some(d.clone());
            self.status_message = format!("Favorite directory set to: {d}");
        } else {
            self.status_message = "No active directory to bookmark.".to_string();
        }
    }

    pub fn open_current_folder_in_explorer(&mut self) {
        let dir = self
            .ws
            .selected_tracks_in_display_order()
            .first()
            .and_then(|t| t.path.parent().map(PathBuf::from))
            .or_else(|| self.settings.last_folder.as_ref().map(PathBuf::from));
        let Some(target) = dir else {
            self.status_message = "No active directory to open.".to_string();
            return;
        };
        if let Err(e) = open::that(&target) {
            tracing::warn!(dir = %target.display(), error = %e, "Failed opening directory in Explorer");
            self.status_message = format!("Failed to open directory: {e}");
        }
    }

    pub fn read_selected_tags(&mut self) {
        let jobs: Vec<(u64, PathBuf)> = self
            .ws
            .target_tracks_for_tool()
            .into_iter()
            .filter(|t| t.subsong_index.is_none())
            .map(|t| (t.id, t.path.clone()))
            .collect();
        if jobs.is_empty() {
            return;
        }
        self.status_message = format!("Reading tags from {} file(s)...", jobs.len());
        self.worker.send(WorkerCommand::ReloadSelectedTracks {
            jobs,
            options: ReadOptions {
                tag_config: self.settings.tag_config.clone(),
                field_mappings: self.settings.field_mappings.clone(),
                list_chapters_as_files: self.settings.list_chapters_as_files,
            },
            library: LibraryScanOptions {
                enabled: self.settings.library_enabled,
                include_dirs: self.settings.library_include_dirs.clone(),
                db_path: self
                    .settings
                    .library_enabled
                    .then(crate::core::platform::default_library_db_path),
            },
        });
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
        let mut dlg = rfd::FileDialog::new()
            .set_file_name(format!("playlist.{ext}"))
            .add_filter("Playlist", &[ext, "m3u8", "m3u", "pls"]);
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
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
        let mut dlg = rfd::FileDialog::new();
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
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

