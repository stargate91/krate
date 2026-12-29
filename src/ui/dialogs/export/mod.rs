mod metadata_tab;
mod playlist_tab;

use eframe::egui;

use crate::core::export::{ExportFormat, PlaylistOptions};
use crate::ui::dialogs::dialog_window;
use crate::ui::{ActiveDialog, KrateApp};

use metadata_tab::show_metadata_tab;
use playlist_tab::show_playlist_tab;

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

