mod appearance_tab;
mod directories_tab;
mod export_tab;
mod files_tab;
mod general_tab;
mod genres_tab;
mod language_tab;
mod library_tab;
mod mappings_tab;
mod messages_tab;
mod networking_tab;
mod playlist_tab;
mod tag_panel_tab;
mod tag_sources_tab;
mod tags_tab;
mod tools_backup_tab;

use eframe::egui;

use crate::core::online_http::configure_http_client;
use crate::core::platform::default_library_db_path;
use crate::core::settings::{AppSettings, FieldSize, TagFamily, TagInputKind};
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer, dialog_window};
use crate::ui::scrollbar::{krate_scroll_vertical, krate_scroll_vertical_fill};
use crate::ui::{ActiveDialog, KrateApp, apply_theme};
use crate::worker::WorkerCommand;

use appearance_tab::show_appearance_tab;
use directories_tab::show_directories_tab;
use export_tab::show_export_tab;
use files_tab::show_files_tab;
use general_tab::show_general_tab;
use genres_tab::show_genres_tab;
use language_tab::show_language_tab;
use library_tab::show_library_tab;
use mappings_tab::show_mappings_tab;
use messages_tab::show_messages_tab;
use networking_tab::show_networking_tab;
use playlist_tab::show_playlist_tab;
use tag_panel_tab::show_tag_panel_tab;
use tag_sources_tab::{show_tag_sources_providers_tab, show_tag_sources_root_tab};
use tags_tab::{show_tags_advanced_tab, show_tags_ape_tab, show_tags_mpeg_tab, show_tags_root_tab};
use tools_backup_tab::show_tools_tab;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionsTab {
    #[default]
    General,
    Messages,
    Files,
    Directories,
    Appearance,
    Library,
    Tags,
    TagsMpeg,
    TagsApe,
    TagsMapping,
    TagsAdvanced,
    TagSources,
    TagSourcesProviders,
    TagPanel,
    Genres,
    Playlist,
    Export,
    Tools,
    Networking,
    Language,
}

impl OptionsTab {
    fn title(self) -> &'static str {
        match self {
            OptionsTab::General => "General",
            OptionsTab::Messages => "Messages",
            OptionsTab::Files => "Files",
            OptionsTab::Directories => "Directories",
            OptionsTab::Appearance => "Appearance",
            OptionsTab::Library => "Library",
            OptionsTab::Tags => "Tags",
            OptionsTab::TagsMpeg => "Mpeg",
            OptionsTab::TagsApe => "Ape, Mpc ...",
            OptionsTab::TagsMapping => "Mapping",
            OptionsTab::TagsAdvanced => "Advanced",
            OptionsTab::TagSources => "Tag Sources",
            OptionsTab::TagSourcesProviders => "Online Providers",
            OptionsTab::TagPanel => "Tag Panel",
            OptionsTab::Genres => "Genres",
            OptionsTab::Playlist => "Playlist",
            OptionsTab::Export => "Export",
            OptionsTab::Tools => "Tools",
            OptionsTab::Networking => "Networking",
            OptionsTab::Language => "Language",
        }
    }
}

pub struct OptionsDialogState {
    pub tab: OptionsTab,
    pub snapshot: Option<AppSettings>,
    pub tags_expanded: bool,
    pub tag_sources_expanded: bool,
    pub mapping_family: TagFamily,
    pub mapping_source: String,
    pub mapping_target: String,
    pub mapping_selected: Option<usize>,
    pub tp_selected: Option<usize>,
    pub tp_modal_open: bool,
    pub tp_editing_idx: Option<usize>,
    pub tp_new_label: String,
    pub tp_new_field: String,
    pub tp_new_default: String,
    pub tp_new_kind: TagInputKind,
    pub tp_new_size: FieldSize,
    pub tp_new_rows: u8,
    pub genre_new_input: String,
    pub tool_new_name: String,
    pub tool_new_exe: String,
    pub tool_new_args: String,
    pub tool_new_all: bool,
    pub tool_selected: Option<usize>,
    pub lib_selected_dir: Option<usize>,
    pub library_stats: Option<crate::core::library_db::LibraryStats>,
}

impl Default for OptionsDialogState {
    fn default() -> Self {
        Self {
            tab: OptionsTab::General,
            snapshot: None,
            tags_expanded: true,
            tag_sources_expanded: true,
            mapping_family: TagFamily::Id3v2,
            mapping_source: String::new(),
            mapping_target: String::new(),
            mapping_selected: None,
            tp_selected: None,
            tp_modal_open: false,
            tp_editing_idx: None,
            tp_new_label: String::new(),
            tp_new_field: String::new(),
            tp_new_default: "<keep>".to_string(),
            tp_new_kind: TagInputKind::Text,
            tp_new_size: FieldSize::Full,
            tp_new_rows: 2,
            genre_new_input: String::new(),
            tool_new_name: String::new(),
            tool_new_exe: String::new(),
            tool_new_args: "\"%_path%\"".to_string(),
            tool_new_all: false,
            tool_selected: None,
            lib_selected_dir: None,
            library_stats: None,
        }
    }
}

pub fn show_options_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    if app.dialogs.options.snapshot.is_none() {
        app.dialogs.options.snapshot = Some(app.settings.clone());
    }

    let s = app.strings();
    let mut open = true;
    let mut commit_ok = false;
    let mut cancel_clicked = false;

    dialog_window(
        ctx,
        "options_dialog_mp3tag_v1",
        "Krate Options",
        &mut open,
        [740.0, 560.0],
        [640.0, 480.0],
    )
    .show(ctx, |ui| {
        dialog_bottom_panel(ui, "options_footer_panel", |ui| {
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    cancel_clicked = true;
                }
                if ui.button(s.btn_ok).clicked() {
                    commit_ok = true;
                }
            });
        });

        let total_w = ui.available_width();
        let body_h = (ui.available_height() - 6.0).max(240.0);
        let gap = ui.spacing().item_spacing.x;
        let nav_w = 166.0;
        let content_w = (total_w - nav_w - gap - 4.0).max(380.0);
        let tokens = rack_ui::theme_tokens(ctx);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(nav_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let inner_h = (body_h - 14.0).max(200.0);
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
                        krate_scroll_vertical_fill(ui, "options_nav_scroll", inner_h, |ui| {
                            ui.with_layout(
                                egui::Layout::top_down_justified(egui::Align::Min),
                                |ui| {
                                    for (tab, label) in [
                                        (OptionsTab::General, "General"),
                                        (OptionsTab::Messages, "Messages"),
                                        (OptionsTab::Files, "Files"),
                                        (OptionsTab::Directories, "Directories"),
                                        (OptionsTab::Appearance, "Appearance"),
                                    ] {
                                        ui.selectable_value(
                                            &mut app.dialogs.options.tab,
                                            tab,
                                            label,
                                        );
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut app.dialogs.options.tab,
                                            OptionsTab::Library,
                                            "Library",
                                        )
                                        .clicked()
                                    {
                                        app.worker.send(WorkerCommand::LibraryRefreshStats {
                                            db_path: default_library_db_path(),
                                        });
                                    }

                                    ui.horizontal(|ui| {
                                        let arrow = if app.dialogs.options.tags_expanded {
                                            "v"
                                        } else {
                                            ">"
                                        };
                                        if ui
                                            .add(egui::Button::new(arrow).frame(false))
                                            .clicked()
                                        {
                                            app.dialogs.options.tags_expanded =
                                                !app.dialogs.options.tags_expanded;
                                        }
                                        ui.selectable_value(
                                            &mut app.dialogs.options.tab,
                                            OptionsTab::Tags,
                                            "Tags",
                                        );
                                    });
                                    if app.dialogs.options.tags_expanded {
                                        ui.indent("opt_tree_tags", |ui| {
                                            for (tab, label) in [
                                                (OptionsTab::TagsMpeg, "Mpeg"),
                                                (OptionsTab::TagsApe, "Ape, Mpc ..."),
                                                (OptionsTab::TagsMapping, "Mapping"),
                                                (OptionsTab::TagsAdvanced, "Advanced"),
                                            ] {
                                                ui.selectable_value(
                                                    &mut app.dialogs.options.tab,
                                                    tab,
                                                    label,
                                                );
                                            }
                                        });
                                    }

                                    ui.horizontal(|ui| {
                                        let arrow = if app.dialogs.options.tag_sources_expanded {
                                            "v"
                                        } else {
                                            ">"
                                        };
                                        if ui
                                            .add(egui::Button::new(arrow).frame(false))
                                            .clicked()
                                        {
                                            app.dialogs.options.tag_sources_expanded =
                                                !app.dialogs.options.tag_sources_expanded;
                                        }
                                        ui.selectable_value(
                                            &mut app.dialogs.options.tab,
                                            OptionsTab::TagSources,
                                            "Tag Sources",
                                        );
                                    });
                                    if app.dialogs.options.tag_sources_expanded {
                                        ui.indent("opt_tree_ts", |ui| {
                                            ui.selectable_value(
                                                &mut app.dialogs.options.tab,
                                                OptionsTab::TagSourcesProviders,
                                                "Online Providers",
                                            );
                                        });
                                    }

                                    for (tab, label) in [
                                        (OptionsTab::TagPanel, "Tag Panel"),
                                        (OptionsTab::Genres, "Genres"),
                                        (OptionsTab::Playlist, "Playlist"),
                                        (OptionsTab::Export, "Export"),
                                        (OptionsTab::Tools, "Tools"),
                                        (OptionsTab::Networking, "Networking"),
                                        (OptionsTab::Language, "Language"),
                                    ] {
                                        ui.selectable_value(
                                            &mut app.dialogs.options.tab,
                                            tab,
                                            label,
                                        );
                                    }
                                },
                            );
                        });
                    });
                },
            );

            ui.allocate_ui_with_layout(
                egui::vec2(content_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_width(content_w);
                    let banner_fill = tokens.accent.gamma_multiply(0.32);
                    egui::Frame::new()
                        .fill(banner_fill)
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .corner_radius(3.0)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.strong(app.dialogs.options.tab.title());
                        });
                    ui.add_space(6.0);

                    let scroll_h = (ui.available_height() - 2.0).max(160.0);
                    krate_scroll_vertical(ui, "options_content_scroll", Some(scroll_h), |ui| {
                        ui.set_max_width(ui.available_width());
                        match app.dialogs.options.tab {
                            OptionsTab::General => show_general_tab(app, ui),
                            OptionsTab::Messages => show_messages_tab(app, ui),
                            OptionsTab::Files => show_files_tab(app, ui),
                            OptionsTab::Directories => show_directories_tab(app, ui),
                            OptionsTab::Appearance => show_appearance_tab(app, ui),
                            OptionsTab::Library => show_library_tab(app, ui),
                            OptionsTab::Tags => show_tags_root_tab(app, ui),
                            OptionsTab::TagsMpeg => show_tags_mpeg_tab(app, ui),
                            OptionsTab::TagsApe => show_tags_ape_tab(app, ui),
                            OptionsTab::TagsMapping => show_mappings_tab(app, ui),
                            OptionsTab::TagsAdvanced => show_tags_advanced_tab(app, ui),
                            OptionsTab::TagSources => show_tag_sources_root_tab(app, ui),
                            OptionsTab::TagSourcesProviders => {
                                show_tag_sources_providers_tab(app, ui);
                            }
                            OptionsTab::TagPanel => show_tag_panel_tab(app, ctx, ui),
                            OptionsTab::Genres => show_genres_tab(app, ui),
                            OptionsTab::Playlist => show_playlist_tab(app, ui),
                            OptionsTab::Export => show_export_tab(app, ui),
                            OptionsTab::Tools => show_tools_tab(app, ui),
                            OptionsTab::Networking => show_networking_tab(app, ui),
                            OptionsTab::Language => show_language_tab(app, ui),
                        }
                    });
                },
            );
        });
    });

    if commit_ok {
        app.dialogs.options.snapshot = None;
        app.dialogs.options.tp_modal_open = false;
        configure_http_client(&app.settings.network);
        apply_theme(ctx, app.settings.ui.theme);
        app.editor.sync_needed = true;
        app.ws.view_dirty = true;
        app.ws.sort_needed = true;
        app.ui_rev = app.ui_rev.wrapping_add(1);
        app.dialogs.active = ActiveDialog::None;
    } else if cancel_clicked || !open {
        if let Some(prev) = app.dialogs.options.snapshot.take() {
            app.settings = prev;
            configure_http_client(&app.settings.network);
            apply_theme(ctx, app.settings.ui.theme);
            app.dialogs.export.playlist_opts.format = app.settings.playlist.format;
            app.dialogs.export.playlist_opts.relative_paths =
                app.settings.playlist.relative_paths;
            app.dialogs.export.playlist_opts.write_extended_info =
                app.settings.playlist.write_extended_info;
            app.dialogs.export.playlist_opts.title_template =
                app.settings.playlist.title_template.clone();
            app.editor.sync_needed = true;
            app.ws.view_dirty = true;
            app.ws.sort_needed = true;
        }
        app.dialogs.options.tp_modal_open = false;
        app.dialogs.active = ActiveDialog::None;
    }
}
