use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::settings::{FieldMappingRule, TagFamily};
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};

pub(super) fn show_mappings_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    let mut remove_idx: Option<usize> = None;
    let mut swap_action: Option<(usize, usize)> = None;
    let len = app.settings.io.field_mappings.len();

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("User-defined field mappings");
        ui.add_space(4.0);

        ui.horizontal_top(|ui| {
            let table_w = (ui.available_width() - 36.0).max(220.0);
            let table_h = 210.0;
            ui.allocate_ui_with_layout(
                egui::vec2(table_w, table_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_height(table_h - 14.0);
                        TableBuilder::new(ui)
                            .id_salt("opt_mappings_table")
                            .striped(true)
                            .auto_shrink([false, false])
                            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                            .column(Column::initial(100.0).at_least(70.0).clip(true))
                            .column(Column::initial(115.0).at_least(70.0).clip(true))
                            .column(Column::remainder().at_least(80.0).clip(true))
                            .header(20.0, |mut hdr| {
                                hdr.col(|ui| {
                                    ui.strong("Tag");
                                });
                                hdr.col(|ui| {
                                    ui.strong("Source");
                                });
                                hdr.col(|ui| {
                                    ui.strong("Target");
                                });
                            })
                            .body(|body| {
                                body.rows(20.0, len, |mut row| {
                                    let idx = row.index();
                                    let rule = &app.settings.io.field_mappings[idx];
                                    let selected = app.dialogs.options.mapping_selected == Some(idx);
                                    row.set_selected(selected);
                                    row.col(|ui| {
                                        if ui
                                            .selectable_label(selected, rule.tag_family.label())
                                            .clicked()
                                        {
                                            app.dialogs.options.mapping_selected = Some(idx);
                                        }
                                    });
                                    row.col(|ui| {
                                        if ui
                                            .selectable_label(
                                                selected,
                                                egui::RichText::new(&rule.source_field).monospace(),
                                            )
                                            .clicked()
                                        {
                                            app.dialogs.options.mapping_selected = Some(idx);
                                        }
                                    });
                                    row.col(|ui| {
                                        if ui
                                            .selectable_label(
                                                selected,
                                                egui::RichText::new(&rule.target_field).monospace(),
                                            )
                                            .clicked()
                                        {
                                            app.dialogs.options.mapping_selected = Some(idx);
                                        }
                                    });
                                });
                            });
                    });
                },
            );

            let sel = app
                .dialogs
                .options
                .mapping_selected
                .filter(|&i| i < len);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if small_icon_button(ui, IconKind::Clear, sel.is_some())
                    .on_hover_text("Remove selected mapping")
                    .clicked()
                {
                    remove_idx = sel;
                }
                ui.add_space(6.0);
                if small_icon_button(ui, IconKind::ArrowUp, sel.is_some_and(|i| i > 0))
                    .clicked()
                    && let Some(i) = sel
                {
                    swap_action = Some((i, i - 1));
                }
                if small_icon_button(
                    ui,
                    IconKind::ArrowDown,
                    sel.is_some_and(|i| i + 1 < len),
                )
                .clicked()
                    && let Some(i) = sel
                {
                    swap_action = Some((i, i + 1));
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("mapping_family_combo")
                .width(105.0)
                .selected_text(app.dialogs.options.mapping_family.label())
                .show_ui(ui, |ui| {
                    for fam in TagFamily::ALL {
                        ui.selectable_value(
                            &mut app.dialogs.options.mapping_family,
                            fam,
                            fam.label(),
                        );
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.options.mapping_source)
                    .desired_width(120.0)
                    .hint_text("Source (TPE2)"),
            );
            ui.label("->");
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.options.mapping_target)
                    .desired_width(120.0)
                    .hint_text("Target (ALBUMARTIST)"),
            );
            let can_add = !app.dialogs.options.mapping_source.trim().is_empty()
                && !app.dialogs.options.mapping_target.trim().is_empty();
            if small_icon_button(ui, IconKind::Plus, can_add)
                .on_hover_text("Add mapping rule")
                .clicked()
            {
                app.settings.io.field_mappings.push(FieldMappingRule {
                    tag_family: app.dialogs.options.mapping_family,
                    source_field: app.dialogs.options.mapping_source.trim().to_string(),
                    target_field: app
                        .dialogs
                        .options
                        .mapping_target
                        .trim()
                        .to_ascii_uppercase(),
                });
                app.dialogs.options.mapping_selected =
                    Some(app.settings.io.field_mappings.len() - 1);
                app.dialogs.options.mapping_source.clear();
                app.dialogs.options.mapping_target.clear();
            }
        });
    });

    if let Some((a, b)) = swap_action {
        app.settings.io.field_mappings.swap(a, b);
        app.dialogs.options.mapping_selected = Some(b);
    }
    if let Some(idx) = remove_idx {
        app.settings.io.field_mappings.remove(idx);
        app.dialogs.options.mapping_selected = None;
    }
}
