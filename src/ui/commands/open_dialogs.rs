use std::path::PathBuf;

use crate::core::io::SUPPORTED_EXTENSIONS;
use crate::core::playlist_import::parse_playlist_or_cue_paths;
use crate::core::text_util::decode_text_bytes_lossy;
use crate::ui::KrateApp;

pub(in crate::ui) fn pick_text_or_lyrics_file_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Text / Lyrics", &["txt", "lrc", "nfo", "csv"])
        .pick_file()
}

pub(super) fn file_dialog_in_last_dir(last_folder: Option<&str>) -> rfd::FileDialog {
    let mut dlg = rfd::FileDialog::new();
    if let Some(last) = last_folder {
        let p = PathBuf::from(last);
        if p.exists() {
            dlg = dlg.set_directory(p);
        }
    }
    dlg
}

impl KrateApp {
    pub fn open_folder_dialog(&mut self, append: bool) {
        let dlg = file_dialog_in_last_dir(self.settings.history.last_folder.as_deref());
        if let Some(folder) = dlg.pick_folder() {
            self.settings.history.last_folder = Some(folder.display().to_string());
            self.settings.record_recent_folder(&folder);
            self.scan_paths(vec![folder], append);
        }
    }

    pub fn open_playlist_dialog(&mut self, append: bool) {
        let dlg = file_dialog_in_last_dir(self.settings.history.last_folder.as_deref())
            .add_filter("Playlists & CUE", &["m3u", "m3u8", "pls", "cue"]);
        if let Some(pl_path) = dlg.pick_file() {
            match parse_playlist_or_cue_paths(&pl_path) {
                Ok(paths) if !paths.is_empty() => {
                    if let Some(parent) = pl_path.parent() {
                        self.settings.history.last_folder = Some(parent.display().to_string());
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
        let dlg = file_dialog_in_last_dir(self.settings.history.last_folder.as_deref())
            .add_filter("Audio", SUPPORTED_EXTENSIONS);
        if let Some(files) = dlg.pick_files()
            && !files.is_empty()
        {
            if let Some(parent) = files[0].parent() {
                self.settings.history.last_folder = Some(parent.display().to_string());
            }
            self.scan_paths(files, append);
        }
    }

    pub fn open_favorite_directory(&mut self) {
        if let Some(fav) = self.settings.presets.favorite_directory.clone() {
            let p = PathBuf::from(&fav);
            if p.is_dir() {
                self.settings.history.last_folder = Some(fav);
                self.settings.record_recent_folder(&p);
                self.scan_paths(vec![p], false);
                return;
            }
            self.status_message = format!("Favorite directory missing: {fav}. Pick a new folder.");
        }
        let dlg = file_dialog_in_last_dir(self.settings.history.last_folder.as_deref());
        if let Some(folder) = dlg.pick_folder() {
            let s = folder.display().to_string();
            self.settings.presets.favorite_directory = Some(s.clone());
            self.settings.history.last_folder = Some(s);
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
            .or_else(|| self.settings.history.last_folder.clone());
        if let Some(d) = dir {
            self.settings.presets.favorite_directory = Some(d.clone());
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
            .or_else(|| self.settings.history.last_folder.as_ref().map(PathBuf::from));
        let Some(target) = dir else {
            self.status_message = "No active directory to open.".to_string();
            return;
        };
        if let Err(e) = open::that(&target) {
            tracing::warn!(dir = %target.display(), error = %e, "Failed opening directory in Explorer");
            self.status_message = format!("Failed to open directory: {e}");
        }
    }

    pub fn pick_text_to_tag_file_dialog(&mut self) {
        let dlg = file_dialog_in_last_dir(self.settings.history.last_folder.as_deref())
            .add_filter("Text / CSV", &["txt", "csv", "tsv", "log"]);
        let Some(path) = dlg.pick_file() else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                self.dialogs.patterns.text_to_tag_content = decode_text_bytes_lossy(&bytes);
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed reading Text-to-Tag file");
                self.status_message = format!("Failed to read text file: {e}");
            }
        }
    }
}

