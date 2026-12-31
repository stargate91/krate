mod menus;

use eframe::egui;

use crate::ui::icons::{IconKind, compact_icon_button};
use crate::ui::{ActiveDialog, KrateApp};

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

    let tokens = rack_ui::theme_tokens(&ctx);
    let top_frame = egui::Frame::new()
        .fill(tokens.bg_header)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .stroke(egui::Stroke::NONE);

    egui::Panel::top("top_toolbar")
        .frame(top_frame)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if let Some(logo) = &app.app_logo_texture {
                    ui.add(
                        egui::Image::new(logo)
                            .fit_to_exact_size(egui::vec2(20.0, 20.0))
                            .corner_radius(4.0),
                    )
                    .on_hover_text("Krate");
                    ui.add_space(2.0);
                }
                show_menu_bar(app, s, ui, &ctx, &menu_state);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    rack_ui::draw_window_controls(ui, &rack_ui::WindowControlLabels::default());
                    let title = if !app.settings.general.show_dir_in_window_title {
                        "Krate".to_string()
                    } else if !app.settings.general.window_title_pattern.trim().is_empty() {
                        if let Some(tr) = app
                            .ws
                            .selected_tracks_in_display_order()
                            .first()
                            .copied()
                            .or_else(|| {
                                app.ws
                                    .visible_indices
                                    .first()
                                    .map(|&i| &app.ws.tracks[i])
                            })
                        {
                            crate::core::pattern::format_track_template(
                                tr,
                                1,
                                app.ws.visible_indices.len().max(1),
                                &app.settings.general.window_title_pattern,
                                false,
                            )
                        } else if let Some(dir) = app.settings.history.last_folder.as_deref() {
                            format!("Krate - {dir}")
                        } else {
                            "Krate".to_string()
                        }
                    } else if let Some(dir) = app.settings.history.last_folder.as_deref() {
                        format!("Krate - {dir}")
                    } else {
                        "Krate".to_string()
                    };
                    rack_ui::draw_titlebar_drag_strip(ui, &title);
                });
            });

            ui.separator();

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;

            let save_badge = (dirty_total > 0).then(|| dirty_total.to_string());
            if compact_icon_button(
                ui,
                IconKind::Save,
                dirty_total > 0 && !app.worker_status.saving,
                dirty_total > 0,
                save_badge.as_deref(),
            )
            .on_hover_text(s.tip_save)
            .clicked()
            {
                app.save_dirty_tracks(false);
            }
            if compact_icon_button(
                ui,
                IconKind::RemoveTag,
                has_selection && !app.worker_status.saving,
                false,
                None,
            )
            .on_hover_text("Remove Tag (Ctrl+R)")
            .clicked()
            {
                app.strip_all_tags_selected();
            }
            if compact_icon_button(ui, IconKind::ReadTag, has_tracks, false, None)
                .on_hover_text("Read Tag from Disk (Ctrl+T)")
                .clicked()
            {
                app.read_selected_tags();
            }
            if compact_icon_button(ui, IconKind::Undo, can_undo, false, None)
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
            if compact_icon_button(ui, IconKind::Redo, can_redo, false, None)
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
            if compact_icon_button(ui, IconKind::Revert, dirty_total > 0, false, None)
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

            if compact_icon_button(ui, IconKind::Folder, true, false, None)
                .on_hover_text(s.tip_open_folder)
                .clicked()
            {
                app.open_folder_dialog(false);
            }
            if compact_icon_button(ui, IconKind::FolderAdd, true, false, None)
                .on_hover_text("Add Directory (Ctrl+H)")
                .clicked()
            {
                app.open_folder_dialog(true);
            }
            if compact_icon_button(ui, IconKind::Plus, true, false, None)
                .on_hover_text(s.tip_add_files)
                .clicked()
            {
                app.open_files_dialog(true);
            }
            if compact_icon_button(
                ui,
                IconKind::Star,
                true,
                app.settings.presets.favorite_directory.is_some(),
                None,
            )
            .on_hover_text("Favorite Directory (Ctrl+M)")
            .clicked()
            {
                app.open_favorite_directory();
            }
            if compact_icon_button(
                ui,
                IconKind::Explorer,
                has_selection || app.settings.history.last_folder.is_some(),
                false,
                None,
            )
            .on_hover_text("Open in Explorer")
            .clicked()
            {
                app.open_current_folder_in_explorer();
            }
            if compact_icon_button(ui, IconKind::Playlist, has_tracks, false, None)
                .on_hover_text("Playlist (all files) (Ctrl+P)")
                .clicked()
            {
                app.save_playlist_quick(false);
            }
            if compact_icon_button(ui, IconKind::Export, has_tracks, false, None)
                .on_hover_text("Export... (Ctrl+E)")
                .clicked()
            {
                app.dialogs.export.tab = 1;
                app.dialogs.active = ActiveDialog::Export;
            }

            ui.separator();

            if compact_icon_button(
                ui,
                IconKind::TagPanel,
                true,
                app.settings.ui.show_tag_panel,
                None,
            )
            .on_hover_text("Tag Panel (Ctrl+Q)")
            .clicked()
            {
                app.settings.ui.show_tag_panel = !app.settings.ui.show_tag_panel;
            }
            if compact_icon_button(
                ui,
                IconKind::Filter,
                true,
                app.settings.ui.show_filter_bar,
                None,
            )
            .on_hover_text("Filter (F3)")
            .clicked()
            {
                app.settings.ui.show_filter_bar = !app.settings.ui.show_filter_bar;
                if app.settings.ui.show_filter_bar {
                    app.filter_focus_requested = true;
                }
                app.ws.view_dirty = true;
            }
            if compact_icon_button(ui, IconKind::ExtendedTags, has_tracks, false, None)
                .on_hover_text("Extended Tags (Alt+T)")
                .clicked()
            {
                app.open_extended_tags_dialog();
            }
            if compact_icon_button(
                ui,
                IconKind::Refresh,
                !app.last_scan_paths.is_empty() || app.settings.history.last_folder.is_some(),
                false,
                None,
            )
            .on_hover_text("Refresh (F5)")
            .clicked()
            {
                app.refresh_workspace();
            }

            ui.separator();

            if compact_icon_button(ui, IconKind::TagToFile, has_tracks, false, None)
                .on_hover_text("Tag - Filename (Alt+1)")
                .clicked()
            {
                app.dialogs.active = ActiveDialog::TagToFilename;
            }
            if compact_icon_button(ui, IconKind::FileToTag, has_tracks, false, None)
                .on_hover_text("Filename - Tag (Alt+2)")
                .clicked()
            {
                app.dialogs.active = ActiveDialog::FilenameToTag;
            }
            if compact_icon_button(ui, IconKind::FileToFile, has_tracks, false, None)
                .on_hover_text("Filename - Filename (Alt+3)")
                .clicked()
            {
                app.dialogs.active = ActiveDialog::FilenameToFilename;
            }
            if compact_icon_button(ui, IconKind::TextToTag, has_tracks, false, None)
                .on_hover_text("Text file - Tag (Alt+4)")
                .clicked()
            {
                app.dialogs.active = ActiveDialog::TextToTag;
            }
            if compact_icon_button(ui, IconKind::TagToTag, has_tracks, false, None)
                .on_hover_text("Tag - Tag (Alt+5)")
                .clicked()
            {
                app.dialogs.active = ActiveDialog::TagToTag;
            }
            if compact_icon_button(ui, IconKind::Hash, has_tracks, false, None)
                .on_hover_text("Auto-numbering Wizard (Ctrl+K)")
                .clicked()
            {
                app.dialogs.active = ActiveDialog::TrackNumbering;
            }
            if compact_icon_button(ui, IconKind::Actions, has_tracks, false, None)
                .on_hover_text("Action Groups (Alt+6)")
                .clicked()
            {
                app.open_action_groups_dialog();
            }
            if compact_icon_button(ui, IconKind::Bolt, has_tracks, false, None)
                .on_hover_text("Actions (Quick) (Alt+Shift+6)")
                .clicked()
            {
                app.open_quick_action_dialog();
            }

            ui.separator();

            if compact_icon_button(ui, IconKind::Globe, has_tracks, false, None)
                .on_hover_text("Tag Sources (Ctrl+I)")
                .clicked()
            {
                app.open_musicbrainz_dialog();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if compact_icon_button(ui, IconKind::Options, true, false, None)
                    .on_hover_text("Options (Ctrl+O)")
                    .clicked()
                {
                    app.dialogs.active = ActiveDialog::Options;
                }
                if compact_icon_button(ui, IconKind::Columns, true, false, None)
                    .on_hover_text("Customize Columns")
                    .clicked()
                {
                    app.dialogs.active = ActiveDialog::Columns;
                }
            });
        });
    });
}
