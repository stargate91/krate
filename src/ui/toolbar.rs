use eframe::egui;

use crate::core::settings::ThemeMode;
use crate::ui::icons::{IconKind, icon_button};
use crate::ui::{ActiveDialog, KrateApp, apply_theme};

pub fn show_toolbar(app: &mut KrateApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let s = app.strings();
    let dirty_total = app.dirty_count();
    let has_selection = !app.selected_ids.is_empty();
    let has_tracks = !app.tracks.is_empty();
    let can_undo = app.history.can_undo();
    let can_redo = app.history.can_redo();

    egui::Panel::top("top_toolbar").show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(s.menu_file, |ui| {
                if ui.button(s.menu_open_folder).clicked() {
                    ui.close();
                    app.open_folder_dialog(false);
                }
                if ui.button(s.menu_add_folder).clicked() {
                    ui.close();
                    app.open_folder_dialog(true);
                }
                if ui.button(s.menu_open_files).clicked() {
                    ui.close();
                    app.open_files_dialog(false);
                }
                if ui.button(s.menu_add_files).clicked() {
                    ui.close();
                    app.open_files_dialog(true);
                }
                ui.separator();
                if ui
                    .add_enabled(
                        dirty_total > 0 && !app.worker_status.saving,
                        egui::Button::new(format!("{} ({dirty_total})  Ctrl+S", s.menu_save_all)),
                    )
                    .clicked()
                {
                    ui.close();
                    app.save_dirty_tracks(false);
                }
                if ui
                    .add_enabled(
                        has_selection && !app.worker_status.saving,
                        egui::Button::new(s.menu_save_selected),
                    )
                    .clicked()
                {
                    ui.close();
                    app.save_dirty_tracks(true);
                }
                ui.separator();
                ui.checkbox(&mut app.settings.use_id3v23, s.menu_id3v23);
                ui.checkbox(&mut app.settings.remove_legacy_tags, s.menu_strip_legacy);
                ui.separator();
                if ui
                    .add_enabled(has_selection, egui::Button::new(s.menu_preview_internal))
                    .clicked()
                {
                    ui.close();
                    app.preview_selected_internally();
                }
                if ui
                    .add_enabled(has_selection, egui::Button::new(s.menu_open_external))
                    .clicked()
                {
                    ui.close();
                    app.open_selected_in_player();
                }
                ui.separator();
                if ui.button(s.menu_quit).clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button(s.menu_edit, |ui| {
                let undo_text = match app.history.undo_label() {
                    Some(lbl) => format!("{}: {lbl}  (Ctrl+Z)", s.menu_undo),
                    None => format!("{} (Ctrl+Z)", s.menu_undo),
                };
                if ui.add_enabled(can_undo, egui::Button::new(undo_text)).clicked() {
                    ui.close();
                    app.undo();
                }
                let redo_text = match app.history.redo_label() {
                    Some(lbl) => format!("{}: {lbl}  (Ctrl+Y)", s.menu_redo),
                    None => format!("{} (Ctrl+Y)", s.menu_redo),
                };
                if ui.add_enabled(can_redo, egui::Button::new(redo_text)).clicked() {
                    ui.close();
                    app.redo();
                }
                ui.separator();
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_select_all))
                    .clicked()
                {
                    ui.close();
                    app.selected_ids.clear();
                    for &idx in &app.visible_indices {
                        app.selected_ids.insert(app.tracks[idx].id);
                    }
                    app.editor_sync_needed = true;
                }
                if ui
                    .add_enabled(has_selection, egui::Button::new(s.menu_clear_selection))
                    .clicked()
                {
                    ui.close();
                    app.selected_ids.clear();
                    app.editor_sync_needed = true;
                }
                ui.separator();
                if ui
                    .add_enabled(has_selection, egui::Button::new(s.menu_revert_selected))
                    .clicked()
                {
                    ui.close();
                    app.revert_selected();
                }
                if ui
                    .add_enabled(dirty_total > 0, egui::Button::new(s.menu_revert_all))
                    .clicked()
                {
                    ui.close();
                    app.revert_all_dirty();
                }
            });

            ui.menu_button(s.menu_tools, |ui| {
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_t2f))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::TagToFilename;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_f2t))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::FilenameToTag;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_numbering))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::TrackNumbering;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_batch))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.batch_error = None;
                    app.dialogs.active = ActiveDialog::BatchActions;
                }
            });

            ui.menu_button(s.menu_online, |ui| {
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_musicbrainz))
                    .clicked()
                {
                    ui.close();
                    app.open_musicbrainz_dialog();
                }
            });

            ui.menu_button(s.menu_view, |ui| {
                if ui.button(s.menu_columns).clicked() {
                    ui.close();
                    app.dialogs.active = ActiveDialog::Columns;
                }
                if !app.scan_error_log.is_empty()
                    && ui
                        .button(format!(
                            "{} ({})",
                            s.menu_scan_errors,
                            app.scan_error_log.len()
                        ))
                        .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::ScanErrors;
                }
                ui.separator();
                ui.label(s.menu_theme);
                for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System] {
                    if ui
                        .selectable_label(app.settings.theme == mode, s.theme_label(mode))
                        .clicked()
                    {
                        app.settings.theme = mode;
                        apply_theme(&ctx, mode);
                        ui.close();
                    }
                }
            });
        });

        ui.separator();

        ui.horizontal_wrapped(|ui| {
            if icon_button(ui, IconKind::Folder, s.btn_folder, true, false)
                .on_hover_text(s.tip_open_folder)
                .clicked()
            {
                app.open_folder_dialog(false);
            }
            if icon_button(ui, IconKind::Plus, s.btn_files, true, false)
                .on_hover_text(s.tip_add_files)
                .clicked()
            {
                app.open_files_dialog(true);
            }

            let save_label = if dirty_total > 0 {
                format!("{} ({dirty_total})", s.btn_save)
            } else {
                s.btn_save.to_string()
            };
            if icon_button(
                ui,
                IconKind::Save,
                &save_label,
                dirty_total > 0 && !app.worker_status.saving,
                dirty_total > 0,
            )
            .on_hover_text(s.tip_save)
            .clicked()
            {
                app.save_dirty_tracks(false);
            }

            if icon_button(ui, IconKind::Undo, "", can_undo, false)
                .on_hover_text(
                    app.history
                        .undo_label()
                        .map(|l| format!("{}: {l} (Ctrl+Z)", s.menu_undo))
                        .unwrap_or_else(|| format!("{} (Ctrl+Z)", s.menu_undo)),
                )
                .clicked()
            {
                app.undo();
            }
            if icon_button(ui, IconKind::Redo, "", can_redo, false)
                .on_hover_text(
                    app.history
                        .redo_label()
                        .map(|l| format!("{}: {l} (Ctrl+Y)", s.menu_redo))
                        .unwrap_or_else(|| format!("{} (Ctrl+Y)", s.menu_redo)),
                )
                .clicked()
            {
                app.redo();
            }

            if icon_button(ui, IconKind::Revert, s.btn_revert, dirty_total > 0, false)
                .on_hover_text(s.tip_revert)
                .clicked()
            {
                if has_selection {
                    app.revert_selected();
                } else {
                    app.revert_all_dirty();
                }
            }

            ui.separator();

            if ui
                .add_enabled(has_tracks, egui::Button::new(s.btn_t2f))
                .clicked()
            {
                app.dialogs.active = ActiveDialog::TagToFilename;
            }
            if ui
                .add_enabled(has_tracks, egui::Button::new(s.btn_f2t))
                .clicked()
            {
                app.dialogs.active = ActiveDialog::FilenameToTag;
            }
            if icon_button(ui, IconKind::Hash, s.btn_numbering, has_tracks, false).clicked() {
                app.dialogs.active = ActiveDialog::TrackNumbering;
            }
            if icon_button(ui, IconKind::Bolt, s.btn_batch, has_tracks, false).clicked() {
                app.dialogs.batch_error = None;
                app.dialogs.active = ActiveDialog::BatchActions;
            }

            ui.separator();

            if icon_button(ui, IconKind::Globe, s.btn_musicbrainz, has_tracks, false).clicked() {
                app.open_musicbrainz_dialog();
            }
            if icon_button(ui, IconKind::Play, s.btn_preview, has_selection, false)
                .on_hover_text(s.tip_preview)
                .clicked()
            {
                app.preview_selected_internally();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (theme_icon, next_theme) = match app.settings.theme {
                    ThemeMode::Dark => (IconKind::ThemeDark, ThemeMode::Light),
                    ThemeMode::Light => (IconKind::ThemeLight, ThemeMode::System),
                    ThemeMode::System => (IconKind::ThemeSystem, ThemeMode::Dark),
                };
                if icon_button(
                    ui,
                    theme_icon,
                    s.theme_label(app.settings.theme),
                    true,
                    false,
                )
                .on_hover_text(s.tip_theme)
                .clicked()
                {
                    app.settings.theme = next_theme;
                    apply_theme(&ctx, next_theme);
                }
                if icon_button(ui, IconKind::Columns, s.btn_columns, true, false).clicked() {
                    app.dialogs.active = ActiveDialog::Columns;
                }
            });
        });
    });
}
