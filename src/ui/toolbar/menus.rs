use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::settings::ThemeMode;
use crate::ui::menus_shared::{
    SharedConvertAction, SharedTagSourceAction, menu_item_row, render_action_groups_menu_items,
    render_convert_menu_items, render_tag_sources_menu_items,
};
use crate::ui::{ActiveDialog, KrateApp, apply_theme};

pub(super) struct MenuBarState {
    pub dirty_total: usize,
    pub has_selection: bool,
    pub has_tracks: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

fn menu_item(ui: &mut egui::Ui, enabled: bool, label: &str, shortcut: &str) -> bool {
    menu_item_row(ui, enabled, None, false, label, shortcut, 210.0)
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
            if !app.settings.history.recent_folders.is_empty() {
                ui.menu_button("Recent Folders", |ui| {
                    let recents = app.settings.history.recent_folders.clone();
                    for dir_str in recents {
                        if ui.button(&dir_str).clicked() {
                            ui.close();
                            let p = std::path::PathBuf::from(&dir_str);
                            if p.exists() {
                                app.settings.history.last_folder = Some(dir_str);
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
                has_selection || app.settings.history.last_folder.is_some(),
                "Set Current Folder as Favorite",
                "",
            ) {
                app.set_current_folder_as_favorite();
            }
            if menu_item(
                ui,
                has_selection || app.settings.history.last_folder.is_some(),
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
                !app.last_scan_paths.is_empty() || app.settings.history.last_folder.is_some(),
                s.menu_refresh,
                "F5",
            ) {
                app.refresh_workspace();
            }
            ui.separator();
            if ui
                .checkbox(&mut app.settings.ui.show_tag_panel, "Tag Panel  (Ctrl+Q)")
                .changed()
            {
                ui.close();
            }
            if ui
                .checkbox(&mut app.settings.ui.show_filter_bar, "Filter  (F3)")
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
                .checkbox(&mut app.settings.ui.natural_sorting, "Natural Sorting")
                .changed()
            {
                app.ws.view_dirty = true;
                app.ws.sort_needed = true;
                ui.close();
            }
            ui.checkbox(&mut app.settings.ui.show_grid_lines, "Grid Lines");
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
                        .selectable_label(app.settings.ui.theme == mode, s.theme_label(mode))
                        .clicked()
                    {
                        app.settings.ui.theme = mode;
                        apply_theme(ctx, mode);
                        ui.close();
                    }
                }
            });
        });

        ui.menu_button(s.menu_convert, |ui| {
            ui.set_min_width(240.0);
            if let Some(conv) = render_convert_menu_items(ui, s, has_tracks, false, true) {
                match conv {
                    SharedConvertAction::OpenDialog(dlg) => app.dialogs.active = dlg,
                    SharedConvertAction::ImportCueTags => app.import_cue_tags_dialog(),
                }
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
                if let Some(grp) =
                    render_action_groups_menu_items(ui, &app.settings.presets.action_groups, has_tracks)
                    && let Err(e) = app.execute_action_groups(&[grp])
                {
                    tracing::warn!(error = %e, "Failed running action group from menu");
                    app.status_message = e;
                }
            });
            ui.separator();
            if menu_item(ui, has_tracks, "Optimize FLAC (4 KB padding)", "") {
                app.optimize_flac_selected();
            }
        });

        ui.menu_button(s.menu_tag_sources, |ui| {
            ui.set_min_width(240.0);
            let web_sources = app.definitions.web_sources.clone();
            let last_provider = app.dialogs.online.last_provider.clone();
            if let Some(ts) = render_tag_sources_menu_items(
                ui,
                &web_sources,
                &last_provider,
                has_tracks,
                false,
                true,
                "Ctrl+I",
            ) {
                match ts {
                    SharedTagSourceAction::OpenProvider(p, mode) => app.open_tag_source(p, mode),
                    SharedTagSourceAction::OpenCoverSearch => app.open_online_cover_search(),
                    SharedTagSourceAction::RepeatLast => app.open_musicbrainz_dialog(),
                }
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
