use eframe::egui;

use crate::core::settings::{FieldMappingRule, TagFamily};
use crate::ui::KrateApp;
use crate::ui::dialogs::dialog_bottom_panel;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;

pub(super) fn show_mappings_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.label(
        egui::RichText::new(
            "Map format-specific raw fields/frames to canonical field names (e.g. ID3v2 TPE2 -> ALBUMARTIST, Vorbis DATE -> YEAR).",
        )
        .small()
        .color(ui.visuals().weak_text_color()),
    );
    ui.add_space(6.0);

    dialog_bottom_panel(ui, "opt_mappings_add_panel", |ui| {
        ui.strong("Add Mapping Rule:");
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("mapping_family_combo")
                .width(110.0)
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
                    .desired_width(140.0)
                    .hint_text("Source (e.g. TPE2)"),
            );
            ui.label("->");
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.options.mapping_target)
                    .desired_width(140.0)
                    .hint_text("Target (e.g. ALBUMARTIST)"),
            );
            let can_add = !app.dialogs.options.mapping_source.trim().is_empty()
                && !app.dialogs.options.mapping_target.trim().is_empty();
            if ui.add_enabled(can_add, egui::Button::new("Add")).clicked() {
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
                app.dialogs.options.mapping_source.clear();
                app.dialogs.options.mapping_target.clear();
            }
        });
    });

    let mut remove_idx: Option<usize> = None;
    let list_h = (ui.available_height() - 2.0).max(120.0);
    krate_scroll_vertical_fill(ui, "field_mappings_scroll", list_h, |ui| {
        egui::Grid::new("field_mappings_grid")
            .striped(true)
            .num_columns(4)
            .show(ui, |ui| {
                ui.strong("Tag Format");
                ui.strong("Source Field");
                ui.strong("Target Field");
                ui.label("");
                ui.end_row();

                for (idx, rule) in app.settings.io.field_mappings.iter().enumerate() {
                    ui.label(rule.tag_family.label());
                    ui.label(egui::RichText::new(&rule.source_field).monospace());
                    ui.label(egui::RichText::new(&rule.target_field).monospace());
                    if small_icon_button(ui, IconKind::Clear, true).clicked() {
                        remove_idx = Some(idx);
                    }
                    ui.end_row();
                }
            });
    });

    if let Some(idx) = remove_idx {
        app.settings.io.field_mappings.remove(idx);
    }
}

