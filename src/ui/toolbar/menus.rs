use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::settings::ThemeMode;
use crate::ui::{ActiveDialog, KrateApp, apply_theme};

pub(super) struct MenuBarState {
    pub dirty_total: usize,
    pub has_selection: bool,
    pub has_tracks: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

fn menu_item(ui: &mut egui::Ui, enabled: bool, label: &str, shortcut: &str) -> bool {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let label_galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), egui::Color32::WHITE);
    let sc_galley = if shortcut.is_empty() {
        None
    } else {
        Some(
            ui.painter()
                .layout_no_wrap(shortcut.to_string(), font, egui::Color32::WHITE),
        )
    };
    let pad_x = 6.0;
    let gap = if sc_galley.is_some() { 18.0 } else { 0.0 };
    let needed_w = label_galley.size().x
        + sc_galley.as_ref().map_or(0.0, |g| g.size().x)
        + pad_x * 2.0
        + gap;
    let width = needed_w.max(ui.available_width()).max(210.0);
    let height = ui.spacing().interact_size.y;

    let clicked = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
            if ui.is_rect_visible(rect) {
                let visuals = ui.style().interact(&resp);
                if resp.hovered() && enabled {
                    ui.painter().rect_filled(
                        rect,
                        visuals.corner_radius,
                        ui.visuals().widgets.hovered.weak_bg_fill,
                    );
                }
                let fg = if enabled {
                    visuals.text_color()
                } else {
                    ui.visuals().weak_text_color()
                };
                ui.painter().galley(
                    egui::pos2(rect.min.x + pad_x, rect.center().y - label_galley.size().y * 0.5),
                    label_galley,
                    fg,
                );
                if let Some(scg) = sc_galley {
                    let sc_color = if enabled {
                        ui.visuals().weak_text_color()
                    } else {
                        ui.visuals().weak_text_color().gamma_multiply(0.6)
                    };
                    ui.painter().galley(
                        egui::pos2(
                            rect.max.x - pad_x - scg.size().x,
                            rect.center().y - scg.size().y * 0.5,
                        ),
                        scg,
                        sc_color,
                    );
                }
            }
            resp.clicked()
        })
        .inner;

    if clicked {
        ui.close();
    }
    clicked
}

pub(super) fn show_menu_bar(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    st: &MenuBarState,
) {
    let MenuBarState {
        dirty_total,
        has_selection,
        has_tracks,
        can_undo,
        can_redo,
    } = *st;

    let tokens = rack_ui::theme_tokens(ctx);
    ui.horizontal(|ui| {
        rack_ui::style_titlebar_menu(ui, &tokens);
        ui.menu_button(s.menu_file, |ui| {
            ui.set_min_width(250.0);
            let not_saving = !app.worker_status.saving;
            let save_all_lbl = if dirty_total > 0 {
                format!("{} ({dirty_total})", s.menu_save_all)
            } else {
                s.menu_save_all.to_string()
            };
            if menu_item(ui, dirty_total > 0 && not_saving, &save_all_lbl, "Ctrl+S") {
                app.save_dirty_tracks(false);
            }
            if menu_item(ui, has_selection && not_saving, s.menu_save_selected, "") {
                app.save_dirty_tracks(true);
            }
            if menu_item(
                ui,
                has_tracks && not_saving,
                "Force Rewrite Selected Tags",
                "Ctrl+Shift+S",
            ) {
                app.force_rewrite_selected_tracks();
            }
            if menu_item(ui, has_selection && not_saving, s.menu_remove_tag, "Ctrl+R") {
                app.strip_all_tags_selected();
            }
            if menu_item(ui, has_tracks, s.menu_read_tag, "Ctrl+T") {
                app.read_selected_tags();
            }

            ui.separator();

            if menu_item(ui, has_tracks, s.menu_playlist_all, "Ctrl+P") {
                app.save_playlist_quick(false);
            }
            if menu_item(ui, has_selection, s.menu_playlist_selected, "") {
                app.save_playlist_quick(true);
            }
            if menu_item(
                ui,
                has_tracks,
                s.menu_generate_playlists,
                "Ctrl+Shift+P",
            ) {
                app.batch_generate_playlists_selected();
            }
            if menu_item(ui, has_tracks, s.menu_export, "Ctrl+E") {
                app.dialogs.export.tab = 1;
                app.dialogs.active = ActiveDialog::Export;
            }

            ui.separator();

            if menu_item(ui, true, s.menu_open_folder, "Ctrl+D") {
                app.open_folder_dialog(false);
            }
            if menu_item(ui, true, s.menu_add_folder, "Ctrl+H") {
                app.open_folder_dialog(true);
            }
            ui.menu_button("Open / Add Files...", |ui| {
                if menu_item(ui, true, s.menu_open_files, "") {
                    app.open_files_dialog(false);
                }
                if menu_item(ui, true, s.menu_add_files, "") {
                    app.open_files_dialog(true);
                }
            });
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
            if menu_item(ui, true, "Load Playlist / Cuesheet...", "") {
                app.open_playlist_dialog(false);
            }
            if menu_item(ui, true, "Add Playlist / Cuesheet...", "") {
                app.open_playlist_dialog(true);
            }
            if menu_item(ui, true, s.menu_favorite_dir, "Ctrl+M") {
                app.open_favorite_directory();
            }
            if menu_item(
                ui,
                has_selection || app.settings.last_folder.is_some(),
                "Set Current Folder as Favorite",
                "",
            ) {
                app.set_current_folder_as_favorite();
            }
            if menu_item(
                ui,
                has_selection || app.settings.last_folder.is_some(),
                s.menu_open_explorer,
                "",
            ) {
                app.open_current_folder_in_explorer();
            }

            ui.separator();

            if menu_item(ui, true, s.menu_options, "Ctrl+O") {
                app.dialogs.active = ActiveDialog::Options;
            }
            if menu_item(ui, true, s.menu_save_config, "") {
                app.export_full_config_zip_dialog();
            }
            if menu_item(ui, true, s.menu_open_config_folder, "") {
                app.open_config_folder();
            }

            ui.separator();

            if menu_item(ui, true, s.menu_quit, "Alt+F4") {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });

        ui.menu_button(s.menu_edit, |ui| {
            ui.set_min_width(250.0);
            let undo_text = match app.ws.history.undo_label() {
                Some(lbl) => format!("{}: {lbl}", s.menu_undo),
                None => s.menu_undo.to_string(),
            };
            if menu_item(ui, can_undo, &undo_text, "Ctrl+Z") {
                app.undo();
            }
            let redo_text = match app.ws.history.redo_label() {
                Some(lbl) => format!("{}: {lbl}", s.menu_redo),
                None => s.menu_redo.to_string(),
            };
            if menu_item(ui, can_redo, &redo_text, "Ctrl+Y") {
                app.redo();
            }

            ui.separator();

            if menu_item(ui, has_selection, s.menu_cut_tags, "Ctrl+X") {
                app.cut_tags_selected();
            }
            if menu_item(ui, has_selection, s.menu_copy_tags, "Ctrl+C") {
                app.copy_tags_selected();
            }
            if menu_item(ui, has_selection, s.menu_paste_tags, "Ctrl+V") {
                app.paste_tags_selected();
            }

            ui.separator();

            if menu_item(ui, has_tracks, "Copy Files to Folder...", "Ctrl+Shift+C") {
                app.copy_or_move_selected(true);
            }
            if menu_item(ui, has_tracks, "Move Files to Folder...", "Ctrl+Shift+V") {
                app.copy_or_move_selected(false);
            }

            ui.separator();

            if menu_item(ui, has_tracks, s.menu_select_all, "Ctrl+A") {
                app.ws.select_all_visible();
                app.invalidate_selection_caches();
            }
            if menu_item(ui, has_selection, s.menu_clear_selection, "Ctrl+U") {
                app.ws.unselect_all();
                app.invalidate_selection_caches();
            }
            if menu_item(ui, has_tracks, "Invert Selection", "Ctrl+Shift+A") {
                app.ws.invert_selection();
                app.invalidate_selection_caches();
            }

            ui.separator();

            if menu_item(ui, has_selection, "Remove from List", "Del") {
                app.remove_selected_from_list();
            }
            if menu_item(
                ui,
                !app.ws.removed_undo_stack.is_empty(),
                "Undo Remove from List",
                "",
            ) {
                app.undo_remove_from_list();
            }
            if menu_item(ui, has_selection, "Delete Files from Disk...", "Ctrl+Del") {
                app.request_delete_selected();
            }

            ui.separator();

            if menu_item(ui, has_selection, s.menu_revert_selected, "") {
                app.revert_selected();
            }
            if menu_item(ui, dirty_total > 0, s.menu_revert_all, "") {
                app.revert_all_dirty();
            }
        });

        ui.menu_button(s.menu_view, |ui| {
            ui.set_min_width(235.0);
            if menu_item(
                ui,
                !app.last_scan_paths.is_empty() || app.settings.last_folder.is_some(),
                s.menu_refresh,
                "F5",
            ) {
                app.refresh_workspace();
            }
            ui.separator();
            if ui
                .checkbox(&mut app.settings.show_tag_panel, "Tag Panel  (Ctrl+Q)")
                .changed()
            {
                ui.close();
            }
            if ui
                .checkbox(&mut app.settings.show_filter_bar, "Filter  (F3)")
                .changed()
            {
                app.ws.view_dirty = true;
                ui.close();
            }
            if menu_item(ui, has_tracks, s.menu_extended_tags, "Alt+T") {
                app.open_extended_tags_dialog();
            }
            if menu_item(ui, has_tracks, "Manage Covers...", "Ctrl+Alt+M") {
                app.open_manage_covers_dialog();
            }
            if menu_item(ui, true, s.menu_columns, "") {
                app.dialogs.active = ActiveDialog::Columns;
            }
            ui.separator();
            if ui
                .checkbox(&mut app.settings.natural_sorting, "Natural Sorting")
                .changed()
            {
                app.ws.view_dirty = true;
                app.ws.sort_needed = true;
                ui.close();
            }
            ui.checkbox(&mut app.settings.show_grid_lines, "Grid Lines");
            if !app.scan_error_log.is_empty()
                && menu_item(
                    ui,
                    true,
                    &format!("{} ({})", s.menu_scan_errors, app.scan_error_log.len()),
                    "",
                )
            {
                app.dialogs.active = ActiveDialog::ScanErrors;
            }
            ui.separator();
            ui.menu_button(s.menu_theme, |ui| {
                for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::System] {
                    if ui
                        .selectable_label(app.settings.theme == mode, s.theme_label(mode))
                        .clicked()
                    {
                        app.settings.theme = mode;
                        apply_theme(ctx, mode);
                        ui.close();
                    }
                }
            });
        });

        ui.menu_button(s.menu_convert, |ui| {
            ui.set_min_width(240.0);
            if menu_item(ui, has_tracks, s.menu_t2f, "Alt+1") {
                app.dialogs.active = ActiveDialog::TagToFilename;
            }
            if menu_item(ui, has_tracks, s.menu_f2t, "Alt+2") {
                app.dialogs.active = ActiveDialog::FilenameToTag;
            }
            if menu_item(ui, has_tracks, s.menu_f2f, "Alt+3") {
                app.dialogs.active = ActiveDialog::FilenameToFilename;
            }
            if menu_item(ui, has_tracks, s.menu_text_to_tag, "Alt+4") {
                app.dialogs.active = ActiveDialog::TextToTag;
            }
            if menu_item(ui, has_tracks, s.menu_t2t, "Alt+5") {
                app.dialogs.active = ActiveDialog::TagToTag;
            }
            if menu_item(ui, has_tracks, "Import Tags from CUE...", "") {
                app.import_cue_tags_dialog();
            }
            ui.separator();
            if menu_item(ui, has_tracks, s.menu_numbering, "Ctrl+K") {
                app.dialogs.active = ActiveDialog::TrackNumbering;
            }
        });

        ui.menu_button(s.menu_actions, |ui| {
            ui.set_min_width(240.0);
            if menu_item(ui, has_tracks, s.menu_batch, "Alt+6") {
                app.open_action_groups_dialog();
            }
            if menu_item(ui, has_tracks, "Actions (Quick)...", "Alt+Shift+6") {
                app.open_quick_action_dialog();
            }
            ui.menu_button("Run Action Group", |ui| {
                let grouped = crate::core::actions::group_action_groups_by_folder(
                    &app.settings.action_groups,
                );
                for (folder, items) in grouped.folders {
                    ui.menu_button(folder, |ui| {
                        for (lbl, grp) in items {
                            if ui.add_enabled(has_tracks, egui::Button::new(lbl)).clicked() {
                                ui.close();
                                if let Err(e) = app.execute_action_groups(&[grp]) {
                                    tracing::warn!(error = %e, "Failed running action group from menu");
                                    app.status_message = e;
                                }
                            }
                        }
                    });
                }
                for grp in grouped.root_groups {
                    if ui
                        .add_enabled(has_tracks, egui::Button::new(&grp.name))
                        .clicked()
                    {
                        ui.close();
                        if let Err(e) = app.execute_action_groups(&[grp]) {
                            tracing::warn!(error = %e, "Failed running action group from menu");
                            app.status_message = e;
                        }
                    }
                }
            });
            ui.separator();
            if menu_item(ui, has_tracks, "Optimize FLAC (4 KB padding)", "") {
                app.optimize_flac_selected();
            }
        });

        ui.menu_button(s.menu_tag_sources, |ui| {
            use crate::core::discogs::DiscogsSearchMode;
            use crate::core::online_types::OnlineProvider;

            ui.set_min_width(240.0);
            if menu_item(ui, has_tracks, "MusicBrainz...", "") {
                app.open_tag_source(OnlineProvider::MusicBrainz, None);
            }
            ui.menu_button("Discogs", |ui| {
                for mode in DiscogsSearchMode::ALL {
                    if menu_item(ui, has_tracks, mode.label(), "") {
                        app.open_tag_source(OnlineProvider::Discogs, Some(mode));
                    }
                }
            });
            if menu_item(ui, has_tracks, "Apple Music (Countries)...", "") {
                app.open_tag_source(OnlineProvider::AppleMusic, None);
            }
            if menu_item(ui, has_tracks, "iTunes Store (Countries)...", "") {
                app.open_tag_source(OnlineProvider::Itunes, None);
            }
            if menu_item(ui, has_tracks, "Bandcamp...", "") {
                app.open_tag_source(OnlineProvider::Bandcamp, None);
            }
            if menu_item(ui, has_tracks, "Deezer...", "") {
                app.open_tag_source(OnlineProvider::Deezer, None);
            }
            ui.separator();
            if menu_item(ui, has_tracks, "AcoustID (Fingerprint)...", "") {
                app.open_tag_source(OnlineProvider::AcoustId, None);
            }
            if menu_item(ui, has_tracks, "GnuDB / Freedb (TOC)...", "") {
                app.open_tag_source(OnlineProvider::GnuDb, None);
            }
            ui.separator();
            let last_lbl = format!("Repeat last ({})", app.dialogs.online.last_provider.label());
            if menu_item(ui, has_tracks, &last_lbl, "Ctrl+I") {
                app.open_musicbrainz_dialog();
            }
        });

        ui.menu_button(s.menu_help, |ui| {
            ui.set_min_width(220.0);
            if menu_item(ui, true, "Keyboard Shortcuts & About...", "") {
                app.dialogs.active = ActiveDialog::HelpShortcuts;
            }
        });
    });
}
