mod general_tab;
mod genres_tab;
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

use crate::core::platform::default_library_db_path;
use crate::core::settings::{FieldSize, TagFamily, TagInputKind};
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer, dialog_window};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use general_tab::show_general_tab;
use genres_tab::show_genres_tab;
use library_tab::show_library_tab;
use mappings_tab::show_mappings_tab;
use messages_tab::show_messages_tab;
use networking_tab::show_networking_tab;
use playlist_tab::show_playlist_tab;
use tag_panel_tab::show_tag_panel_tab;
use tag_sources_tab::show_tag_sources_tab;
use tags_tab::show_tags_tab;
use tools_backup_tab::show_tools_backup_tab;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionsTab {
    #[default]
    General,
    Tags,
    Mappings,
    TagPanel,
    Genres,
    Messages,
    Networking,
    Playlist,
    TagSources,
    ToolsBackup,
    Library,
}

pub struct OptionsDialogState {
    pub tab: OptionsTab,
    pub mapping_family: TagFamily,
    pub mapping_source: String,
    pub mapping_target: String,
    pub tp_new_label: String,
    pub tp_new_field: String,
    pub tp_new_default: String,
    pub tp_new_kind: TagInputKind,
    pub tp_new_size: FieldSize,
    pub genre_new_input: String,
    pub tool_new_name: String,
    pub tool_new_exe: String,
    pub tool_new_args: String,
    pub tool_new_all: bool,
    pub library_stats: Option<crate::core::library_db::LibraryStats>,
}

impl Default for OptionsDialogState {
    fn default() -> Self {
        Self {
            tab: OptionsTab::Tags,
            mapping_family: TagFamily::Id3v2,
            mapping_source: String::new(),
            mapping_target: String::new(),
            tp_new_label: String::new(),
            tp_new_field: String::new(),
            tp_new_default: String::new(),
            tp_new_kind: TagInputKind::Text,
            tp_new_size: FieldSize::Full,
            genre_new_input: String::new(),
            tool_new_name: String::new(),
            tool_new_exe: String::new(),
            tool_new_args: "\"%_path%\"".to_string(),
            tool_new_all: false,
            library_stats: None,
        }
    }
}

pub fn show_options_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;

    dialog_window(
        ctx,
        "options_dialog_v2",
        "Options",
        &mut open,
        [780.0, 480.0],
        [640.0, 380.0],
    )
    .show(ctx, |ui| {
        dialog_bottom_panel(ui, "options_footer_panel", |ui| {
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

        let total_w = ui.available_width();
        let body_h = (ui.available_height() - 2.0).max(200.0);
        let gap = ui.spacing().item_spacing.x;
        let nav_w = 168.0;
        let content_w = (total_w - nav_w - gap - 2.0).max(380.0);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(nav_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let inner_w = ui.available_width();
                        let inner_h = ui.available_height().max(180.0);
                        ui.set_min_size(egui::vec2(inner_w, inner_h));
                        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::General,
                                "General",
                            );
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::Tags,
                                "Tags (MPEG / Encoding)",
                            );
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::Mappings,
                                "Field Mappings",
                            );
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::TagPanel,
                                "Tag Panel",
                            );
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::Genres,
                                "Genres",
                            );
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::Messages,
                                "Messages",
                            );
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::Networking,
                                "Networking",
                            );
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::Playlist,
                                "Playlist",
                            );
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::TagSources,
                                "Tag Sources",
                            );
                            ui.selectable_value(
                                &mut app.dialogs.options.tab,
                                OptionsTab::ToolsBackup,
                                "Tools",
                            );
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
                        });
                    });
                },
            );

            ui.allocate_ui_with_layout(
                egui::vec2(content_w, body_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let inner_w = ui.available_width();
                        let inner_h = ui.available_height().max(180.0);
                        ui.set_min_size(egui::vec2(inner_w, inner_h));
                        match app.dialogs.options.tab {
                            OptionsTab::General => show_general_tab(app, ui),
                            OptionsTab::Tags => show_tags_tab(app, ui),
                            OptionsTab::Mappings => show_mappings_tab(app, ui),
                            OptionsTab::TagPanel => show_tag_panel_tab(app, ui),
                            OptionsTab::Genres => show_genres_tab(app, ui),
                            OptionsTab::Messages => show_messages_tab(app, ui),
                            OptionsTab::Networking => show_networking_tab(app, ui),
                            OptionsTab::Playlist => show_playlist_tab(app, ui),
                            OptionsTab::TagSources => show_tag_sources_tab(app, ui),
                            OptionsTab::ToolsBackup => show_tools_backup_tab(app, ui),
                            OptionsTab::Library => show_library_tab(app, ui),
                        }
                    });
                },
            );
        });
    });

    if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

