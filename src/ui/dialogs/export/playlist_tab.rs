use std::path::Path;

use eframe::egui;

use crate::core::export::{PlaylistFormat, render_playlist, render_playlist_bytes};
use crate::core::i18n::Strings;
use crate::ui::KrateApp;
use crate::ui::dialogs::dialog_footer;
use crate::ui::scrollbar::krate_scroll_vertical_fill;

pub(super) fn show_playlist_tab(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    close_clicked: &mut bool,
) {
    let mut save_playlist_clicked = false;

    ui.horizontal(|ui| {
        ui.label(s.lbl_playlist_format);
        egui::ComboBox::from_id_salt("playlist_fmt_combo")
            .selected_text(app.dialogs.export.playlist_opts.format.label())
            .show_ui(ui, |ui| {
                for fmt in [
                    PlaylistFormat::M3u8,
                    PlaylistFormat::M3u,
                    PlaylistFormat::Pls,
                ] {
                    ui.selectable_value(
                        &mut app.dialogs.export.playlist_opts.format,
                        fmt,
                        fmt.label(),
                    );
                }
            });
    });
    ui.checkbox(
        &mut app.dialogs.export.playlist_opts.relative_paths,
        s.lbl_relative_paths,
    );
    ui.horizontal(|ui| {
        ui.label(s.lbl_title_template);
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.export.playlist_opts.title_template)
                .desired_width(300.0),
        );
    });

    let has_targets = !app.ws.visible_indices.is_empty() || !app.ws.selected_ids.is_empty();
    let cache_key = (
        app.ui_rev,
        app.dialogs.export.playlist_opts.format,
        app.dialogs.export.playlist_opts.relative_paths,
        app.dialogs.export.playlist_opts.title_template.clone(),
    );
    let preview_head = {
        let ws = &app.ws;
        let opts = &app.dialogs.export.playlist_opts;
        let (_, head) = app.dialogs.playlist_preview.get_or_compute(cache_key, || {
            let targets = ws.target_tracks_for_tool();
            let preview_dir = targets
                .first()
                .and_then(|t| t.path.parent())
                .unwrap_or_else(|| Path::new("."));
            let dummy_pl = preview_dir.join(format!("playlist.{}", opts.format.ext()));
            let preview = render_playlist(&targets, &dummy_pl, opts);
            let head: String = preview.lines().take(24).collect::<Vec<_>>().join("\n");
            (String::new(), head)
        });
        head.clone()
    };

    ui.separator();
    ui.label(s.lbl_preview_output);
    let prev_w = ui.available_width();
    let prev_h = (ui.available_height() - 74.0).max(160.0);
    ui.allocate_ui_with_layout(
        egui::vec2(prev_w, prev_h),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let iw = ui.available_width();
                let ih = ui.available_height().max(140.0);
                ui.set_min_size(egui::vec2(iw, ih));
                krate_scroll_vertical_fill(ui, "playlist_preview_scroll", ih, |ui| {
                    let mut preview_ro = preview_head;
                    ui.add(
                        egui::TextEdit::multiline(&mut preview_ro)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .interactive(false),
                    );
                });
            });
        },
    );

    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Batch per-folder name:");
        ui.add(
            egui::TextEdit::singleline(&mut app.settings.playlist_batch_pattern)
                .desired_width(200.0)
                .hint_text("%album%.m3u8"),
        );
        if ui
            .add_enabled(
                has_targets,
                egui::Button::new("Generate Per-Folder (Ctrl+Shift+P)"),
            )
            .clicked()
        {
            app.batch_generate_playlists_selected();
        }
    });
    dialog_footer(ui, |ui| {
        if ui.button(s.btn_close).clicked() {
            *close_clicked = true;
        }
        if ui
            .add_enabled(has_targets, egui::Button::new(s.btn_save_file))
            .clicked()
        {
            save_playlist_clicked = true;
        }
    });

    if save_playlist_clicked {
        save_playlist_to_disk(app);
    }
}

fn save_playlist_to_disk(app: &mut KrateApp) {
    let ext = app.dialogs.export.playlist_opts.format.ext();
    let mut dlg = rfd::FileDialog::new()
        .set_file_name(format!("playlist.{ext}"))
        .add_filter("Playlist", &[ext]);
    if let Some(last) = &app.settings.last_folder {
        let p = Path::new(last);
        if p.exists() {
            dlg = dlg.set_directory(p);
        }
    }
    if let Some(save_path) = dlg.save_file() {
        let targets = app.ws.target_tracks_for_tool();
        let bytes = render_playlist_bytes(&targets, &save_path, &app.dialogs.export.playlist_opts);
        match std::fs::write(&save_path, bytes) {
            Ok(()) => {
                app.status_message = format!("Saved playlist: {}", save_path.display());
            }
            Err(e) => {
                tracing::warn!(path = %save_path.display(), error = %e, "Failed saving playlist");
                app.status_message = format!("Failed to save playlist: {e}");
            }
        }
    }
}

