mod metadata_tab;
mod playlist_tab;

use eframe::egui;

use crate::core::export::{ExportFormat, ExportOutput, PlaylistFormat, PlaylistOptions};
use crate::core::library_db::ExportDialogPrefs;
use crate::ui::dialogs::{PreviewCache, dialog_window};
use crate::ui::{ActiveDialog, KrateApp};

use metadata_tab::show_metadata_tab;
use playlist_tab::show_playlist_tab;

type MetadataExportPreviewKey = (
    u64,
    ExportFormat,
    String,
    String,
    String,
    Option<String>,
    Vec<(String, String)>,
);

pub struct ExportDialogState {
    pub tab: usize,
    pub playlist_opts: PlaylistOptions,
    pub format: ExportFormat,
    pub custom_header: String,
    pub custom_row: String,
    pub custom_footer: String,
    pub per_file: bool,
    pub per_file_expr: String,
    pub append: bool,
    pub playlist_preview: PreviewCache<(u64, PlaylistFormat, bool, String), (String, String)>,
    pub metadata_preview: PreviewCache<MetadataExportPreviewKey, (ExportOutput, String)>,
}

impl Default for ExportDialogState {
    fn default() -> Self {
        Self {
            tab: 0,
            playlist_opts: PlaylistOptions::default(),
            format: ExportFormat::Csv,
            custom_header: "Artist\tAlbum\tTrack\tTitle\n".to_string(),
            custom_row: "%artist%\t%album%\t%track%\t%title%\n".to_string(),
            custom_footer: String::new(),
            per_file: false,
            per_file_expr: "%_folderpath%export.txt".to_string(),
            append: false,
            playlist_preview: PreviewCache::default(),
            metadata_preview: PreviewCache::default(),
        }
    }
}

impl ExportDialogState {
    pub fn apply_prefs(&mut self, p: ExportDialogPrefs) {
        self.tab = p.tab.min(1);
        self.playlist_opts = p.playlist_opts;
        self.format = p.format;
        self.custom_header = p.custom_header;
        self.custom_row = p.custom_row;
        self.custom_footer = p.custom_footer;
        self.per_file = p.per_file;
        self.per_file_expr = p.per_file_expr;
        self.append = p.append;
    }

    pub fn to_prefs(&self) -> ExportDialogPrefs {
        ExportDialogPrefs {
            tab: self.tab,
            playlist_opts: self.playlist_opts.clone(),
            format: self.format,
            custom_header: self.custom_header.clone(),
            custom_row: self.custom_row.clone(),
            custom_footer: self.custom_footer.clone(),
            per_file: self.per_file,
            per_file_expr: self.per_file_expr.clone(),
            append: self.append,
        }
    }
}

pub fn show_export_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut close_clicked = false;

    dialog_window(
        ctx,
        "export_dialog_v2",
        s.dlg_export_title,
        &mut open,
        [740.0, 500.0],
        [560.0, 380.0],
    )
    .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.dialogs.export.tab, 0, s.tab_playlist);
                ui.selectable_value(&mut app.dialogs.export.tab, 1, s.tab_metadata_export);
            });
            ui.separator();

            if app.dialogs.export.tab == 0 {
                show_playlist_tab(app, s, ui, &mut close_clicked);
            } else {
                show_metadata_tab(app, s, ui, &mut close_clicked);
            }
        });

    if close_clicked || !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

