use std::path::PathBuf;

use crate::core::io::{ReadOptions, SaveOptions};
use crate::core::model::Track;
use crate::ui::KrateApp;
use crate::worker::{LibraryScanOptions, WorkerCommand};

impl KrateApp {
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
            recursive: self.settings.io.scan_subdirectories,
            options: ReadOptions {
                tag_config: self.settings.io.tag_config.clone(),
                field_mappings: self.settings.io.field_mappings.clone(),
                list_chapters_as_files: self.settings.io.list_chapters_as_files,
            },
            library: LibraryScanOptions {
                enabled: self.settings.io.library_enabled,
                include_dirs: self.settings.io.library_include_dirs.clone(),
                db_path: self
                    .settings
                    .io
                    .library_enabled
                    .then(crate::core::platform::default_library_db_path),
            },
        });
    }

    pub fn refresh_workspace(&mut self) {
        if !self.last_scan_paths.is_empty() {
            let paths = self.last_scan_paths.clone();
            self.scan_paths(paths, false);
        } else if let Some(last) = &self.settings.history.last_folder {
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
        if self.settings.io.auto_save_on_batch
            && !self.worker_status.saving
            && self.ws.dirty_count() > 0
        {
            self.save_dirty_tracks(false);
        }
    }

    pub(in crate::ui) fn dispatch_save_tracks(&mut self, to_save: Vec<Track>) {
        let s = self.strings();
        let id3v1_trunc_count = if self.settings.io.tag_config.write.id3v1 {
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
                remove_others: self.settings.io.tag_config.remove.id3v1
                    && self.settings.io.tag_config.remove.ape,
                tag_config: self.settings.io.tag_config.clone(),
                preserve_mtime: self.settings.io.preserve_mtime,
                field_mappings: self.settings.io.field_mappings.clone(),
            },
            library_db_path: self
                .settings
                .io
                .library_enabled
                .then(crate::core::platform::default_library_db_path),
        });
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
                tag_config: self.settings.io.tag_config.clone(),
                field_mappings: self.settings.io.field_mappings.clone(),
                list_chapters_as_files: self.settings.io.list_chapters_as_files,
            },
            library: LibraryScanOptions {
                enabled: self.settings.io.library_enabled,
                include_dirs: self.settings.io.library_include_dirs.clone(),
                db_path: self
                    .settings
                    .io
                    .library_enabled
                    .then(crate::core::platform::default_library_db_path),
            },
        });
    }
}
