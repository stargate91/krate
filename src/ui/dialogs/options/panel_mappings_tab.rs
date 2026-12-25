use eframe::egui;

use crate::core::settings::{
    FieldMappingRule, FieldSize, TagFamily, TagInputKind, TagPanelFieldDef,
    default_tag_panel_fields,
};
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};

fn render_kind_combo(id: impl std::hash::Hash + std::fmt::Debug, kind: &mut TagInputKind, ui: &mut egui::Ui) {
    let selected = match kind {
        TagInputKind::Text => "Text",
        TagInputKind::Multiline => "Multiline",
        TagInputKind::Checkbox => "Checkbox",
        TagInputKind::GenreCombo => "Genre",
        TagInputKind::Heading => "Heading",
        TagInputKind::ReadOnlyInfo => "Info",
    };
    egui::ComboBox::from_id_salt(id)
        .width(85.0)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            ui.selectable_value(kind, TagInputKind::Text, "Text");
            ui.selectable_value(kind, TagInputKind::Multiline, "Multiline");
            ui.selectable_value(kind, TagInputKind::Checkbox, "Checkbox");
            ui.selectable_value(kind, TagInputKind::GenreCombo, "Genre");
            ui.selectable_value(kind, TagInputKind::Heading, "Heading");
            ui.selectable_value(kind, TagInputKind::ReadOnlyInfo, "Info (Read-only)");
        });
}

fn render_size_combo(id: impl std::hash::Hash + std::fmt::Debug, size: &mut FieldSize, ui: &mut egui::Ui) {
    let selected = match size {
        FieldSize::Full => "Full",
        FieldSize::Half => "Half",
    };
    egui::ComboBox::from_id_salt(id)
        .width(55.0)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            ui.selectable_value(size, FieldSize::Full, "Full");
            ui.selectable_value(size, FieldSize::Half, "Half");
        });
}

pub(super) fn show_mappings_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.label(
        egui::RichText::new(
            "Map format-specific raw fields/frames to canonical field names (e.g. ID3v2 TPE2 -> ALBUMARTIST, Vorbis DATE -> YEAR).",
        )
        .small()
        .color(ui.visuals().weak_text_color()),
    );
    ui.add_space(6.0);

    let mut remove_idx: Option<usize> = None;
    egui::ScrollArea::vertical()
        .id_salt("field_mappings_scroll")
        .max_height(220.0)
        .show(ui, |ui| {
            egui::Grid::new("field_mappings_grid")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    ui.strong("Tag Format");
                    ui.strong("Source Field");
                    ui.strong("Target Field");
                    ui.label("");
                    ui.end_row();

                    for (idx, rule) in app.settings.field_mappings.iter().enumerate() {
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
        app.settings.field_mappings.remove(idx);
    }

    ui.separator();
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
                .desired_width(150.0)
                .hint_text("Source (e.g. TPE2)"),
        );
        ui.label("->");
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.options.mapping_target)
                .desired_width(150.0)
                .hint_text("Target (e.g. ALBUMARTIST)"),
        );
        let can_add = !app.dialogs.options.mapping_source.trim().is_empty()
            && !app.dialogs.options.mapping_target.trim().is_empty();
        if ui.add_enabled(can_add, egui::Button::new("Add")).clicked() {
            app.settings.field_mappings.push(FieldMappingRule {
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
}

pub(super) fn show_tag_panel_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.label(
        egui::RichText::new("Customize which fields appear in the left Tag Panel, their order, and input style.")
            .small()
            .color(ui.visuals().weak_text_color()),
    );
    ui.add_space(6.0);

    let len = app.settings.tag_panel_fields.len();
    let mut swap_action: Option<(usize, usize)> = None;
    let mut remove_idx: Option<usize> = None;

    egui::ScrollArea::vertical()
        .id_salt("tag_panel_fields_scroll")
        .max_height(240.0)
        .show(ui, |ui| {
            for idx in 0..len {
                let f = &mut app.settings.tag_panel_fields[idx];
                ui.horizontal(|ui| {
                    ui.checkbox(&mut f.visible, "");
                    ui.add(egui::TextEdit::singleline(&mut f.label).desired_width(110.0));
                    ui.add(egui::TextEdit::singleline(&mut f.field_name).desired_width(110.0));
                    render_kind_combo(("tp_kind", idx), &mut f.kind, ui);
                    if f.kind == TagInputKind::Multiline {
                        ui.add(egui::DragValue::new(&mut f.desired_rows).range(1..=12));
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut f.default_value)
                            .desired_width(85.0)
                            .hint_text("<keep>"),
                    );
                    render_size_combo(("tp_size", idx), &mut f.size, ui);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if small_icon_button(ui, IconKind::Clear, true).clicked() {
                            remove_idx = Some(idx);
                        }
                        if small_icon_button(ui, IconKind::ArrowDown, idx + 1 < len).clicked() {
                            swap_action = Some((idx, idx + 1));
                        }
                        if small_icon_button(ui, IconKind::ArrowUp, idx > 0).clicked() {
                            swap_action = Some((idx, idx - 1));
                        }
                    });
                });
            }
        });

    if let Some((a, b)) = swap_action {
        app.settings.tag_panel_fields.swap(a, b);
        app.editor_sync_needed = true;
    }
    if let Some(idx) = remove_idx {
        app.settings.tag_panel_fields.remove(idx);
        app.editor_sync_needed = true;
    }

    ui.separator();
    ui.strong("Add Tag Panel Field:");
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.options.tp_new_label)
                .desired_width(110.0)
                .hint_text("Label (e.g. BPM)"),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.options.tp_new_field)
                .desired_width(95.0)
                .hint_text("Field (e.g. BPM)"),
        );
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.options.tp_new_default)
                .desired_width(75.0)
                .hint_text("Default"),
        );
        render_kind_combo("tp_new_kind", &mut app.dialogs.options.tp_new_kind, ui);
        render_size_combo("tp_new_size", &mut app.dialogs.options.tp_new_size, ui);
        let can_add = !app.dialogs.options.tp_new_label.trim().is_empty()
            && !app.dialogs.options.tp_new_field.trim().is_empty();
        if ui.add_enabled(can_add, egui::Button::new("Add")).clicked() {
            app.settings.tag_panel_fields.push(TagPanelFieldDef {
                label: app.dialogs.options.tp_new_label.trim().to_string(),
                field_name: app.dialogs.options.tp_new_field.trim().to_ascii_uppercase(),
                kind: app.dialogs.options.tp_new_kind,
                size: app.dialogs.options.tp_new_size,
                visible: true,
                desired_rows: 2,
                default_value: app.dialogs.options.tp_new_default.trim().to_string(),
            });
            app.dialogs.options.tp_new_label.clear();
            app.dialogs.options.tp_new_field.clear();
            app.dialogs.options.tp_new_default.clear();
            app.editor_sync_needed = true;
        }
    });
    ui.add_space(4.0);
    if ui.button("Reset Default Panel Fields").clicked() {
        app.settings.tag_panel_fields = default_tag_panel_fields();
        app.editor_sync_needed = true;
    }
}

pub(super) fn show_genres_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.checkbox(
        &mut app.settings.use_only_custom_genres,
        "Show only user-defined genres (hide built-in genre presets)",
    );
    ui.add_space(6.0);
    let mut del_genre: Option<usize> = None;
    egui::ScrollArea::vertical()
        .id_salt("custom_genres_scroll")
        .max_height(220.0)
        .show(ui, |ui| {
            for (idx, g) in app.settings.custom_genres.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(g);
                    if small_icon_button(ui, IconKind::Clear, true).clicked() {
                        del_genre = Some(idx);
                    }
                });
            }
        });
    if let Some(idx) = del_genre {
        app.settings.custom_genres.remove(idx);
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.dialogs.options.genre_new_input)
                .desired_width(220.0)
                .hint_text("Add custom genre (e.g. Post-Rock)"),
        );
        let trimmed = app.dialogs.options.genre_new_input.trim().to_string();
        if ui.add_enabled(!trimmed.is_empty(), egui::Button::new("Add")).clicked() {
            if !app
                .settings
                .custom_genres
                .iter()
                .any(|g| g.eq_ignore_ascii_case(&trimmed))
            {
                app.settings.custom_genres.push(trimmed);
            }
            app.dialogs.options.genre_new_input.clear();
        }
    });
}
