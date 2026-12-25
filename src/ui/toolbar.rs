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
                if ui.button("Change Directory...  Ctrl+N").clicked() {
                    ui.close();
                    app.open_folder_dialog(false);
                }
                if !app.settings.recent_folders.is_empty() {
                    ui.menu_button("Recent Folders", |ui| {
                        let recents = app.settings.recent_folders.clone();
                        for dir_str in recents {
                            if ui.button(&dir_str).clicked() {
                                ui.close();
                                let p = std::path::PathBuf::from(&dir_str);
                                if p.exists() {
                                    app.settings.last_folder = Some(dir_str);
                                    app.scan_paths(vec![p], false);
                                } else {
                                    app.status_message = "Folder no longer exists.".to_string();
                                }
                            }
                        }
                    });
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
                if ui.button("Load Playlist / CUE...").clicked() {
                    ui.close();
                    app.open_playlist_dialog(false);
                }
                if ui.button("Add Playlist / CUE...").clicked() {
                    ui.close();
                    app.open_playlist_dialog(true);
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Import Tags from CUE..."))
                    .clicked()
                {
                    ui.close();
                    app.import_cue_tags_dialog();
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
                if ui
                    .add_enabled(
                        has_tracks && !app.worker_status.saving,
                        egui::Button::new("Force Rewrite Selected Tags  Ctrl+Shift+S"),
                    )
                    .clicked()
                {
                    ui.close();
                    app.force_rewrite_selected_tracks();
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_export))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::Export;
                }
                if ui
                    .add_enabled(
                        has_tracks,
                        egui::Button::new("Batch Generate Playlists (Ctrl+Shift+P)"),
                    )
                    .clicked()
                {
                    ui.close();
                    app.batch_generate_playlists_selected();
                }
                if ui
                    .add_enabled(!app.last_scan_paths.is_empty(), egui::Button::new(s.menu_refresh))
                    .clicked()
                {
                    ui.close();
                    app.refresh_workspace();
                }
                ui.separator();
                if ui
                    .checkbox(&mut app.settings.use_id3v23, s.menu_id3v23)
                    .changed()
                {
                    app.settings.sync_tag_config_from_legacy_flags();
                }
                if ui
                    .checkbox(&mut app.settings.remove_legacy_tags, s.menu_strip_legacy)
                    .changed()
                {
                    app.settings.sync_tag_config_from_legacy_flags();
                }
                if ui.button(s.menu_options).clicked() {
                    ui.close();
                    app.dialogs.active = ActiveDialog::Options;
                }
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
                    .add_enabled(has_selection, egui::Button::new(s.menu_copy_tags))
                    .clicked()
                {
                    ui.close();
                    app.copy_tags_selected();
                }
                if ui
                    .add_enabled(has_selection, egui::Button::new(s.menu_cut_tags))
                    .clicked()
                {
                    ui.close();
                    app.cut_tags_selected();
                }
                if ui
                    .add_enabled(has_selection, egui::Button::new(s.menu_paste_tags))
                    .clicked()
                {
                    ui.close();
                    app.paste_tags_selected();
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
                    app.unselect_all();
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Invert Selection (Ctrl+Shift+A)"))
                    .clicked()
                {
                    ui.close();
                    app.invert_selection();
                }
                if ui
                    .add_enabled(has_selection, egui::Button::new("Remove from List (Del)"))
                    .clicked()
                {
                    ui.close();
                    app.remove_selected_from_list();
                }
                if ui
                    .add_enabled(
                        !app.removed_undo_stack.is_empty(),
                        egui::Button::new("Undo Remove from List"),
                    )
                    .clicked()
                {
                    ui.close();
                    app.undo_remove_from_list();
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
                ui.separator();
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_extended_tags))
                    .clicked()
                {
                    ui.close();
                    app.open_extended_tags_dialog();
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
                    .add_enabled(has_tracks, egui::Button::new(s.menu_f2f))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::FilenameToFilename;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_text_to_tag))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::TextToTag;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_t2t))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.active = ActiveDialog::TagToTag;
                }
                ui.separator();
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
                    app.dialogs.batch.error = None;
                    app.dialogs.active = ActiveDialog::BatchActions;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Quick Action...  Alt+Shift+6"))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.batch.error = None;
                    if app.dialogs.batch.tab == crate::ui::dialogs::BatchTab::Groups {
                        app.dialogs.batch.tab = crate::ui::dialogs::BatchTab::Case;
                    }
                    app.dialogs.active = ActiveDialog::QuickAction;
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Action Groups...  Alt+6"))
                    .clicked()
                {
                    ui.close();
                    app.dialogs.batch.error = None;
                    app.dialogs.batch.tab = crate::ui::dialogs::BatchTab::Groups;
                    app.dialogs.active = ActiveDialog::BatchActions;
                }
                ui.menu_button("Run Action Group", |ui| {
                    let groups = app.settings.action_groups.clone();
                    let mut root_groups = Vec::new();
                    let mut folders: std::collections::BTreeMap<
                        String,
                        Vec<(String, crate::core::actions::ActionGroup)>,
                    > = std::collections::BTreeMap::new();
                    for grp in groups {
                        if let Some((folder, sub)) = grp.name.split_once('#') {
                            folders
                                .entry(folder.trim().to_string())
                                .or_default()
                                .push((sub.trim().to_string(), grp));
                        } else {
                            root_groups.push(grp);
                        }
                    }
                    for (folder, items) in folders {
                        ui.menu_button(folder, |ui| {
                            for (lbl, grp) in items {
                                if ui.add_enabled(has_tracks, egui::Button::new(lbl)).clicked() {
                                    ui.close();
                                    if let Err(e) = app.execute_action_groups(&[grp]) {
                                        app.status_message = e;
                                    }
                                }
                            }
                        });
                    }
                    for grp in root_groups {
                        if ui.add_enabled(has_tracks, egui::Button::new(&grp.name)).clicked() {
                            ui.close();
                            if let Err(e) = app.execute_action_groups(&[grp]) {
                                app.status_message = e;
                            }
                        }
                    }
                });
                ui.separator();
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Optimize FLAC (4 KB padding)"))
                    .clicked()
                {
                    ui.close();
                    app.optimize_flac_selected();
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new(s.menu_strip_all_tags))
                    .clicked()
                {
                    ui.close();
                    app.strip_all_tags_selected();
                }
            });

            ui.menu_button(s.menu_online, |ui| {
                use crate::core::discogs::DiscogsSearchMode;
                use crate::core::online_types::OnlineProvider;

                if ui
                    .add_enabled(has_tracks, egui::Button::new("MusicBrainz..."))
                    .clicked()
                {
                    ui.close();
                    app.open_tag_source(OnlineProvider::MusicBrainz, None);
                }
                ui.menu_button("Discogs", |ui| {
                    for mode in DiscogsSearchMode::ALL {
                        if ui
                            .add_enabled(has_tracks, egui::Button::new(mode.label()))
                            .clicked()
                        {
                            ui.close();
                            app.open_tag_source(OnlineProvider::Discogs, Some(mode));
                        }
                    }
                });
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Apple Music (Countries)..."))
                    .clicked()
                {
                    ui.close();
                    app.open_tag_source(OnlineProvider::AppleMusic, None);
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("iTunes Store (Countries)..."))
                    .clicked()
                {
                    ui.close();
                    app.open_tag_source(OnlineProvider::Itunes, None);
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Bandcamp..."))
                    .clicked()
                {
                    ui.close();
                    app.open_tag_source(OnlineProvider::Bandcamp, None);
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("Deezer..."))
                    .clicked()
                {
                    ui.close();
                    app.open_tag_source(OnlineProvider::Deezer, None);
                }
                ui.separator();
                if ui
                    .add_enabled(has_tracks, egui::Button::new("AcoustID (Fingerprint)..."))
                    .clicked()
                {
                    ui.close();
                    app.open_tag_source(OnlineProvider::AcoustId, None);
                }
                if ui
                    .add_enabled(has_tracks, egui::Button::new("GnuDB / Freedb (TOC)..."))
                    .clicked()
                {
                    ui.close();
                    app.open_tag_source(OnlineProvider::GnuDb, None);
                }
                let src_names: Vec<String> = app
                    .dialogs
                    .src_scripts
                    .iter()
                    .map(|s| s.name.clone())
                    .collect();
                if !src_names.is_empty() {
                    ui.separator();
                    for name in src_names {
                        if ui
                            .add_enabled(has_tracks, egui::Button::new(format!(".src: {name}")))
                            .clicked()
                        {
                            ui.close();
                            app.open_tag_source(OnlineProvider::SrcScript(name), None);
                        }
                    }
                }
                ui.separator();
                let last_lbl = format!(
                    "Repeat last ({})  Ctrl+I",
                    app.dialogs.online.last_provider.label()
                );
                if ui
                    .add_enabled(has_tracks, egui::Button::new(last_lbl))
                    .clicked()
                {
                    ui.close();
                    app.open_musicbrainz_dialog();
                }
            });

            ui.menu_button(s.menu_view, |ui| {
                if ui
                    .checkbox(&mut app.settings.show_tag_panel, "Tag Panel  Ctrl+Q")
                    .changed()
                {
                    ui.close();
                }
                if ui
                    .checkbox(&mut app.settings.show_filter_bar, "Filter Bar (F3)")
                    .changed()
                {
                    app.view_dirty = true;
                    ui.close();
                }
                if ui
                    .checkbox(&mut app.settings.natural_sorting, "Natural Sorting")
                    .changed()
                {
                    app.view_dirty = true;
                    app.sort_needed = true;
                    ui.close();
                }
                ui.checkbox(&mut app.settings.show_grid_lines, "Grid Lines");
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
