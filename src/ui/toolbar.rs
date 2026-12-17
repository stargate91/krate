use eframe::egui;

use crate::core::settings::ThemeMode;
use crate::ui::icons::{IconKind, icon_button};
use crate::ui::{ActiveDialog, KrateApp, apply_theme};

pub fn show_toolbar(app: &mut KrateApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let dirty_total = app.dirty_count();
    let has_selection = !app.selected_ids.is_empty();
    let has_tracks = !app.tracks.is_empty();
    let can_undo = app.history.can_undo();
    let can_redo = app.history.can_redo();

    egui::Panel::top("top_toolbar").show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("Fájl", |ui| {
                if ui.button("Mappa megnyitása... (Ctrl+O)").clicked() {
                    ui.close();
                    app.open_folder_dialog(false);
                }
                if ui.button("Mappa hozzáadása...").clicked() {
                    ui.close();
                    app.open_folder_dialog(true);
                }
                if ui.button("Fájlok megnyitása...").clicked() {
                    ui.close();
                    app.open_files_dialog(false);
                }
                if ui.button("Fájlok hozzáadása...").clicked() {
                    ui.close();
                    app.open_files_dialog(true);
                }
                ui.separator();
                if ui
                    .add_enabled(
                        dirty_total > 0 && !app.worker_status.saving,
                        egui::Button::new(format!("Összes módosítás mentése ({dirty_total})  Ctrl+S")),
                    )
                    .clicked()
                {
                    ui.close();
                    app.save_dirty_tracks(false);
                }
                if ui
                    .add_enabled(
                        has_selection && !app.worker_status.saving,
                        egui::Button::new("Kijelöltek mentése"),
                    )
                    .clicked()
                {
                    ui.close();
                    app.save_dirty_tracks(true);
                }
                ui.separator();
                ui.checkbox(
                    &mut app.settings.use_id3v23,
                    "MP3 mentés ID3v2.3 formátumban (kompatibilitás)",
                );
                ui.separator();
                if ui
                    .add_enabled(has_selection, egui::Button::new("Belehallgatás (belső lejátszó)"))
                    .clicked()
                {
                    ui.close();
                    app.preview_selected_internally();
                }
                if ui
                    .add_enabled(has_selection, egui::Button::new("Megnyitás rendszerlejátszóban"))
                    .clicked()
                {
                    ui.close();
                    app.open_selected_in_player();
                }
                ui.separator();
                if ui.button("Kilépés").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("Szerkesztés", |ui| {
                let undo_text = match app.history.undo_label() {
                    Some(lbl) => format!("Visszavonás: {lbl}  (Ctrl+Z)"),
                    None => "Visszavonás (Ctrl+Z)".to_string(),
                };
                if ui
                    .add_enabled(can_undo, egui::Button::new(undo_text))
                    .clicked()
                {
                    ui.close();
                    app.undo();
                }
                let redo_text = match app.history.redo_label() {
                    Some(lbl) => format!("Újra: {lbl}  (Ctrl+Y)"),
                    None => "Újra (Ctrl+Y)".to_string(),
                };
                if ui
                    .add_enabled(can_redo, egui::Button::new(redo_text))
                    .clicked()
                {
                    ui.close();
                    app.redo();
                }
                ui.separator();
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Összes látható kijelölése (Ctrl+A)"))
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
                    .add_enabled(has_selection, egui::Button::new("Kijelölés törlése"))
                    .clicked()
                {
                    ui.close();
                    app.selected_ids.clear();
                    app.editor_sync_needed = true;
                }
                ui.separator();
                if ui
                    .add_enabled(has_selection, egui::Button::new("Kijelöltek visszaállítása eredetire"))
                    .clicked()
                {
                    ui.close();
                    app.revert_selected();
                }
                if ui
                    .add_enabled(dirty_total > 0, egui::Button::new("Összes módosítás visszaállítása eredetire"))
                    .clicked()
                {
                    ui.close();
                    app.revert_all_dirty();
                }
            });

            ui.menu_button("Eszközök", |ui| {
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Tag → Fájlnév..."))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::TagToFilename;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Fájlnév → Tag..."))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::FilenameToTag;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Sorszámozó varázsló (Track #)..."))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::TrackNumbering;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Batch Actionök és Action-láncok..."))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.batch_error = None;
                    app.dialogs.active = ActiveDialog::BatchActions;
                }
            });

            ui.menu_button("Online", |ui| {
                if ui
                    .add_enabled(
                        has_tracks,
                        egui::Button::new("MusicBrainz & Cover Art Archive..."),
                    )
                    .clicked()
                {
                    ui.close();
                    app.open_musicbrainz_dialog();
                }
            });

            ui.menu_button("Nézet", |ui| {
                if ui.button("Oszlopok elrejtése / sorrend...").clicked() {
                    ui.close();
                    app.dialogs.active = ActiveDialog::Columns;
                }
                ui.separator();
                ui.label("Téma:");
                for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System] {
                    if ui
                        .selectable_label(app.settings.theme == mode, mode.label())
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
            if icon_button(ui, IconKind::Folder, "Mappa", true, false)
                .on_hover_text("Mappa megnyitása (Ctrl+O)")
                .clicked()
            {
                app.open_folder_dialog(false);
            }
            if icon_button(ui, IconKind::Plus, "Fájlok", true, false)
                .on_hover_text("További audio fájlok hozzáadása")
                .clicked()
            {
                app.open_files_dialog(true);
            }

            let save_label = if dirty_total > 0 {
                format!("Mentés ({dirty_total})")
            } else {
                "Mentés".to_string()
            };
            if icon_button(
                ui,
                IconKind::Save,
                &save_label,
                dirty_total > 0 && !app.worker_status.saving,
                dirty_total > 0,
            )
            .on_hover_text("Módosítások mentése (Ctrl+S)")
            .clicked()
            {
                app.save_dirty_tracks(false);
            }

            if icon_button(ui, IconKind::Undo, "", can_undo, false)
                .on_hover_text(
                    app.history
                        .undo_label()
                        .map(|l| format!("Visszavonás: {l} (Ctrl+Z)"))
                        .unwrap_or_else(|| "Visszavonás (Ctrl+Z)".to_string()),
                )
                .clicked()
            {
                app.undo();
            }
            if icon_button(ui, IconKind::Redo, "", can_redo, false)
                .on_hover_text(
                    app.history
                        .redo_label()
                        .map(|l| format!("Újra: {l} (Ctrl+Y)"))
                        .unwrap_or_else(|| "Újra (Ctrl+Y)".to_string()),
                )
                .clicked()
            {
                app.redo();
            }

            if icon_button(ui, IconKind::Revert, "Visszaállítás", dirty_total > 0, false)
                .on_hover_text("Kijelölt (vagy minden) nem mentett módosítás visszaállítása az eredetire")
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
                .add_enabled(has_tracks, egui::Button::new("Tag → Fájlnév"))
                .clicked()
            {
                app.dialogs.active = ActiveDialog::TagToFilename;
            }
            if ui
                .add_enabled(has_tracks, egui::Button::new("Fájlnév → Tag"))
                .clicked()
            {
                app.dialogs.active = ActiveDialog::FilenameToTag;
            }
            if icon_button(ui, IconKind::Hash, "Sorszámozás", has_tracks, false).clicked() {
                app.dialogs.active = ActiveDialog::TrackNumbering;
            }
            if icon_button(ui, IconKind::Bolt, "Batch Action", has_tracks, false).clicked() {
                app.dialogs.batch_error = None;
                app.dialogs.active = ActiveDialog::BatchActions;
            }

            ui.separator();

            if icon_button(ui, IconKind::Globe, "MusicBrainz", has_tracks, false).clicked() {
                app.open_musicbrainz_dialog();
            }
            if icon_button(ui, IconKind::Play, "Belehallgatás", has_selection, false)
                .on_hover_text("Kijelölt sáv gyors lejátszása")
                .clicked()
            {
                app.preview_selected_internally();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (theme_icon, theme_label, next_theme) = match app.settings.theme {
                    ThemeMode::Dark => (IconKind::ThemeDark, "Sötét", ThemeMode::Light),
                    ThemeMode::Light => (IconKind::ThemeLight, "Világos", ThemeMode::System),
                    ThemeMode::System => (IconKind::ThemeSystem, "Rendszer", ThemeMode::Dark),
                };
                if icon_button(ui, theme_icon, theme_label, true, false)
                    .on_hover_text("Téma váltása (Sötét / Világos / Rendszer)")
                    .clicked()
                {
                    app.settings.theme = next_theme;
                    apply_theme(&ctx, next_theme);
                }
                if icon_button(ui, IconKind::Columns, "Oszlopok", true, false).clicked() {
                    app.dialogs.active = ActiveDialog::Columns;
                }
            });
        });
    });
}
