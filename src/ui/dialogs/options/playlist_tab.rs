use eframe::egui;

use crate::core::export::PlaylistFormat;
use crate::ui::KrateApp;

pub(super) fn show_playlist_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    let mut sync = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Playlist");
        ui.add_space(4.0);
        egui::Grid::new("opt_playlist_grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label("Default filename:");
                if ui
                    .add(
                        egui::TextEdit::singleline(
                            &mut app.settings.playlist.default_filename_pattern,
                        )
                        .desired_width(270.0)
                        .hint_text("%album%.m3u8"),
                    )
                    .changed()
                {
                    sync = true;
                }
                ui.end_row();

                ui.label("Format:");
                egui::ComboBox::from_id_salt("opt_playlist_fmt")
                    .width(200.0)
                    .selected_text(app.settings.playlist.format.label())
                    .show_ui(ui, |ui| {
                        for fmt in [
                            PlaylistFormat::M3u8,
                            PlaylistFormat::M3u,
                            PlaylistFormat::Pls,
                        ] {
                            if ui
                                .selectable_value(
                                    &mut app.settings.playlist.format,
                                    fmt,
                                    fmt.label(),
                                )
                                .clicked()
                            {
                                sync = true;
                            }
                        }
                    });
                ui.end_row();

                ui.label("Extended title format:");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut app.settings.playlist.title_template)
                            .desired_width(270.0)
                            .hint_text("%artist% - %title%"),
                    )
                    .changed()
                {
                    sync = true;
                }
                ui.end_row();

                ui.label("");
                if ui
                    .checkbox(&mut app.settings.playlist.relative_paths, "Use relative paths")
                    .changed()
                {
                    sync = true;
                }
                ui.end_row();

                ui.label("");
                if ui
                    .checkbox(
                        &mut app.settings.playlist.write_extended_info,
                        "Write extended info (#EXTM3U / #EXTINF)",
                    )
                    .changed()
                {
                    sync = true;
                }
                ui.end_row();
            });
    });

    if sync {
        app.settings.patterns.playlist_batch_pattern =
            app.settings.playlist.default_filename_pattern.clone();
        app.dialogs.export.playlist_opts.format = app.settings.playlist.format;
        app.dialogs.export.playlist_opts.relative_paths = app.settings.playlist.relative_paths;
        app.dialogs.export.playlist_opts.write_extended_info =
            app.settings.playlist.write_extended_info;
        app.dialogs.export.playlist_opts.title_template =
            app.settings.playlist.title_template.clone();
    }
}

