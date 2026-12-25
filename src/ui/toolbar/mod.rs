mod menus;

use eframe::egui;

use crate::core::settings::ThemeMode;
use crate::ui::icons::{IconKind, icon_button};
use crate::ui::{ActiveDialog, KrateApp, apply_theme};

use menus::{MenuBarState, show_menu_bar};

pub fn show_toolbar(app: &mut KrateApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let s = app.strings();
    let dirty_total = app.frame_dirty_count;
    let has_selection = !app.ws.selected_ids.is_empty();
    let has_tracks = !app.ws.tracks.is_empty();
    let can_undo = app.ws.history.can_undo();
    let can_redo = app.ws.history.can_redo();
    let menu_state = MenuBarState {
        dirty_total,
        has_selection,
        has_tracks,
        can_undo,
        can_redo,
    };

    egui::Panel::top("top_toolbar").show(ui, |ui| {
        show_menu_bar(app, s, ui, &ctx, &menu_state);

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
                    app.ws
                        .history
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
                    app.ws
                        .history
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
                app.dialogs.batch.error = None;
                app.dialogs.active = ActiveDialog::BatchActions;
            }
            if ui
                .add_enabled(has_tracks, egui::Button::new(s.btn_extended_tags))
                .clicked()
            {
                app.open_extended_tags_dialog();
            }
            if ui
                .add_enabled(has_tracks, egui::Button::new(s.btn_export))
                .clicked()
            {
                app.dialogs.active = ActiveDialog::Export;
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
            if ui
                .add_enabled(!app.last_scan_paths.is_empty(), egui::Button::new(s.btn_refresh))
                .clicked()
            {
                app.refresh_workspace();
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

