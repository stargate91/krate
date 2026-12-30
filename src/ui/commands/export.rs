use std::path::Path;

use crate::core::export::{
    ExportFormat, ExportOutput, default_export_configs_dir, export_metadata_partitioned,
    render_playlist_bytes, write_export_output_to_path,
};
use crate::core::model::Track;
use crate::ui::KrateApp;

use super::open_dialogs::file_dialog_in_last_dir;

pub(in crate::ui) fn write_playlist_with_dialog(
    tracks: &[&Track],
    opts: &crate::core::export::PlaylistOptions,
    last_folder: Option<&str>,
    status_message: &mut String,
) {
    if tracks.is_empty() {
        return;
    }
    let ext = opts.format.ext();
    let dlg = file_dialog_in_last_dir(last_folder)
        .set_file_name(format!("playlist.{ext}"))
        .add_filter("Playlist", &[ext, "m3u8", "m3u", "pls"]);
    let Some(dest) = dlg.save_file() else {
        return;
    };
    let bytes = render_playlist_bytes(tracks, &dest, opts);
    match std::fs::write(&dest, bytes) {
        Ok(()) => {
            *status_message = format!("Playlist saved ({} track(s)): {}", tracks.len(), dest.display());
        }
        Err(e) => {
            tracing::warn!(path = %dest.display(), error = %e, "Failed writing playlist file");
            *status_message = format!("Playlist save failed: {e}");
        }
    }
}

impl KrateApp {
    pub fn save_playlist_from_export_dialog(&mut self) {
        let targets = self.ws.target_tracks_for_tool();
        write_playlist_with_dialog(
            &targets,
            &self.dialogs.export.playlist_opts,
            self.settings.history.last_folder.as_deref(),
            &mut self.status_message,
        );
    }

    pub fn save_export_template_dialog(&mut self, script: &str) {
        let dir = default_export_configs_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            tracing::warn!(dir = %dir.display(), error = %e, "Failed creating export templates directory");
            self.status_message = format!("Failed creating export directory: {e}");
            return;
        }
        let Some(p) = rfd::FileDialog::new()
            .set_directory(&dir)
            .set_file_name("custom.txt")
            .add_filter("Export Template", &["txt"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&p, script) {
            Ok(()) => {
                self.definitions.reload_export_templates();
                self.status_message = format!("Saved export template: {}", p.display());
            }
            Err(e) => {
                tracing::warn!(path = %p.display(), error = %e, "Failed saving export template");
                self.status_message = format!("Failed saving export template: {e}");
            }
        }
    }

    pub fn save_metadata_export_dialog(&mut self, output: &ExportOutput) {
        if self.dialogs.export.format == ExportFormat::CustomTemplate
            && self.dialogs.export.per_file
        {
            let targets = self.ws.target_tracks_for_tool();
            match export_metadata_partitioned(
                &targets,
                &output.content,
                &self.dialogs.export.per_file_expr,
                self.dialogs.export.append,
            ) {
                Ok(written) => {
                    self.status_message =
                        format!("Exported {} file(s) per directory/group.", written.len());
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Partitioned metadata export failed");
                    self.status_message = format!("Export failed: {e}");
                }
            }
            return;
        }

        let default_name = output
            .suggested_filename
            .clone()
            .unwrap_or_else(|| format!("export.{}", self.dialogs.export.format.ext()));
        let ext = Path::new(&default_name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_else(|| self.dialogs.export.format.ext());
        let dlg = file_dialog_in_last_dir(self.settings.history.last_folder.as_deref())
            .set_file_name(&default_name)
            .add_filter("Export", &[ext]);
        if let Some(save_path) = dlg.save_file() {
            match write_export_output_to_path(&save_path, output, self.dialogs.export.append) {
                Ok(()) => {
                    self.status_message = format!("Exported metadata: {}", save_path.display());
                }
                Err(e) => {
                    tracing::warn!(path = %save_path.display(), error = %e, "Failed writing metadata export file");
                    self.status_message = format!("Export failed: {e}");
                }
            }
        }
    }
}
