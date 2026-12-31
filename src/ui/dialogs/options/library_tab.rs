use eframe::egui;

use crate::core::platform::default_library_db_path;
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::worker::WorkerCommand;

pub(super) fn show_library_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    let db_path = default_library_db_path();
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Library");
        ui.add_space(4.0);
        ui.checkbox(
            &mut app.settings.io.library_enabled,
            "Enable Library",
        );
        ui.indent("lib_include_only_indent", |ui| {
            ui.add_enabled_ui(app.settings.io.library_enabled, |ui| {
                ui.checkbox(
                    &mut app.settings.io.include_only_filtered_library_dirs,
                    "Only include these directories",
                );
                let mut rm_dir: Option<usize> = None;
                let mut add_clicked = false;
                ui.horizontal_top(|ui| {
                    let list_w = (ui.available_width() - 36.0).max(200.0);
                    let list_h = 180.0;
                    ui.allocate_ui_with_layout(
                        egui::vec2(list_w, list_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.strong("Path");
                                ui.separator();
                                let inner_h = (ui.available_height() - 4.0).max(110.0);
                                krate_scroll_vertical_fill(
                                    ui,
                                    "lib_include_dirs_scroll",
                                    inner_h,
                                    |ui| {
                                        ui.with_layout(
                                            egui::Layout::top_down_justified(egui::Align::Min),
                                            |ui| {
                                                for (idx, d) in app
                                                    .settings
                                                    .io
                                                    .library_include_dirs
                                                    .iter()
                                                    .enumerate()
                                                {
                                                    let selected =
                                                        app.dialogs.options.lib_selected_dir
                                                            == Some(idx);
                                                    if ui
                                                        .selectable_label(
                                                            selected,
                                                            d.display().to_string(),
                                                        )
                                                        .clicked()
                                                    {
                                                        app.dialogs.options.lib_selected_dir =
                                                            Some(idx);
                                                    }
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                        },
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        if small_icon_button(ui, IconKind::Plus, true)
                            .on_hover_text("Add folder...")
                            .clicked()
                        {
                            add_clicked = true;
                        }
                        let has_sel = app
                            .dialogs
                            .options
                            .lib_selected_dir
                            .is_some_and(|i| i < app.settings.io.library_include_dirs.len());
                        if small_icon_button(ui, IconKind::Clear, has_sel)
                            .on_hover_text("Remove selected folder")
                            .clicked()
                        {
                            rm_dir = app.dialogs.options.lib_selected_dir;
                        }
                    });
                });
                if add_clicked {
                    app.add_library_include_dir_dialog();
                }
                if let Some(idx) = rm_dir {
                    app.settings.io.library_include_dirs.remove(idx);
                    app.dialogs.options.lib_selected_dir = None;
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Cleanup Library").clicked() {
                app.worker.send(WorkerCommand::LibraryCleanup {
                    db_path: db_path.clone(),
                });
            }
            if let Some(st) = &app.dialogs.options.library_stats {
                let size_kb = st.db_size_bytes as f64 / 1024.0;
                ui.label(
                    egui::RichText::new(format!(
                        "{} files | {} covers | {:.1} KB",
                        st.file_count, st.cover_count, size_kb
                    ))
                    .small()
                    .color(ui.visuals().weak_text_color()),
                );
            }
        });
    });
}
