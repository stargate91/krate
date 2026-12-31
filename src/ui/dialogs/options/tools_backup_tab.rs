use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::platform::detect_portable_dir;
use crate::core::settings::ExternalToolDef;
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};

pub(super) fn show_tools_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    let mut del_tool: Option<usize> = None;
    let len = app.settings.presets.external_tools.len();

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Tools (Ctrl+1 .. Ctrl+0)");
        ui.add_space(4.0);

        ui.horizontal_top(|ui| {
            let table_w = (ui.available_width() - 36.0).max(220.0);
            let table_h = 175.0;
            ui.allocate_ui_with_layout(
                egui::vec2(table_w, table_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_height(table_h - 14.0);
                        TableBuilder::new(ui)
                            .id_salt("opt_tools_table")
                            .striped(true)
                            .auto_shrink([false, false])
                            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                            .column(Column::initial(95.0).at_least(60.0).clip(true))
                            .column(Column::initial(160.0).at_least(80.0).clip(true))
                            .column(Column::remainder().at_least(80.0).clip(true))
                            .header(20.0, |mut hdr| {
                                hdr.col(|ui| {
                                    ui.strong("Name");
                                });
                                hdr.col(|ui| {
                                    ui.strong("Path");
                                });
                                hdr.col(|ui| {
                                    ui.strong("Parameter");
                                });
                            })
                            .body(|body| {
                                body.rows(20.0, len, |mut row| {
                                    let idx = row.index();
                                    let tool = &app.settings.presets.external_tools[idx];
                                    let selected = app.dialogs.options.tool_selected == Some(idx);
                                    row.set_selected(selected);
                                    row.col(|ui| {
                                        if ui.selectable_label(selected, &tool.name).clicked() {
                                            app.dialogs.options.tool_selected = Some(idx);
                                        }
                                    });
                                    row.col(|ui| {
                                        if ui.selectable_label(selected, &tool.executable).clicked()
                                        {
                                            app.dialogs.options.tool_selected = Some(idx);
                                        }
                                    });
                                    row.col(|ui| {
                                        if ui
                                            .selectable_label(selected, &tool.args_template)
                                            .clicked()
                                        {
                                            app.dialogs.options.tool_selected = Some(idx);
                                        }
                                    });
                                });
                            });
                    });
                },
            );

            let sel = app.dialogs.options.tool_selected.filter(|&i| i < len);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if small_icon_button(ui, IconKind::Clear, sel.is_some())
                    .on_hover_text("Remove selected tool")
                    .clicked()
                {
                    del_tool = sel;
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.options.tool_new_name)
                    .desired_width(105.0)
                    .hint_text("Name"),
            );
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.options.tool_new_exe)
                    .desired_width(160.0)
                    .hint_text("Executable path"),
            );
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.options.tool_new_args)
                    .desired_width(115.0)
                    .hint_text("\"%_path%\""),
            );
            ui.checkbox(&mut app.dialogs.options.tool_new_all, "All selected");
            let can_add = !app.dialogs.options.tool_new_name.trim().is_empty()
                && !app.dialogs.options.tool_new_exe.trim().is_empty();
            if small_icon_button(ui, IconKind::Plus, can_add)
                .on_hover_text("Add external tool")
                .clicked()
            {
                app.settings.presets.external_tools.push(ExternalToolDef {
                    name: app.dialogs.options.tool_new_name.trim().to_string(),
                    executable: app.dialogs.options.tool_new_exe.trim().to_string(),
                    args_template: app.dialogs.options.tool_new_args.trim().to_string(),
                    for_all_selected: app.dialogs.options.tool_new_all,
                });
                app.dialogs.options.tool_selected =
                    Some(app.settings.presets.external_tools.len() - 1);
                app.dialogs.options.tool_new_name.clear();
                app.dialogs.options.tool_new_exe.clear();
            }
        });
    });

    if let Some(idx) = del_tool {
        app.settings.presets.external_tools.remove(idx);
        app.dialogs.options.tool_selected = None;
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let portable_status = if let Some(p) = detect_portable_dir() {
            format!("Portable Mode ACTIVE ({})", p.display())
        } else {
            "Standard Mode (--portable or 'krate.portable' supported)".to_string()
        };
        ui.label(
            egui::RichText::new(portable_status)
                .small()
                .color(ui.visuals().weak_text_color()),
        );
        if ui.small_button("Open Config Folder").clicked() {
            app.open_config_folder();
        }
    });
}
