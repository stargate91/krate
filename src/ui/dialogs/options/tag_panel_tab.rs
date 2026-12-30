use eframe::egui;

use crate::core::settings::{
    FieldSize, TagInputKind, TagPanelFieldDef, default_tag_panel_fields,
};
use crate::ui::KrateApp;
use crate::ui::dialogs::dialog_bottom_panel;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;

fn render_kind_combo(
    id: impl std::hash::Hash + std::fmt::Debug,
    kind: &mut TagInputKind,
    ui: &mut egui::Ui,
) {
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

fn render_size_combo(
    id: impl std::hash::Hash + std::fmt::Debug,
    size: &mut FieldSize,
    ui: &mut egui::Ui,
) {
    let selected = match size {
        FieldSize::Full => "Full",
        FieldSize::Half => "Half",
        FieldSize::Small => "Small",
    };
    egui::ComboBox::from_id_salt(id)
        .width(55.0)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            ui.selectable_value(size, FieldSize::Full, "Full");
            ui.selectable_value(size, FieldSize::Half, "Half");
            ui.selectable_value(size, FieldSize::Small, "Small");
        });
}

pub(super) fn show_tag_panel_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.label(
        egui::RichText::new("Customize which fields appear in the left Tag Panel, their order, and input style.")
            .small()
            .color(ui.visuals().weak_text_color()),
    );
    ui.add_space(6.0);

    let len = app.settings.ui.tag_panel_fields.len();
    let mut swap_action: Option<(usize, usize)> = None;
    let mut remove_idx: Option<usize> = None;

    dialog_bottom_panel(ui, "opt_tag_panel_add_panel", |ui| {
        ui.strong("Add Tag Panel Field:");
        ui.horizontal_wrapped(|ui| {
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
                app.settings.ui.tag_panel_fields.push(TagPanelFieldDef {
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
                app.editor.sync_needed = true;
            }
            if ui.button("Reset Defaults").clicked() {
                app.settings.ui.tag_panel_fields = default_tag_panel_fields();
                app.editor.sync_needed = true;
            }
        });
    });

    let list_h = (ui.available_height() - 2.0).max(120.0);
    krate_scroll_vertical_fill(ui, "tag_panel_fields_scroll", list_h, |ui| {
        for idx in 0..len {
            let f = &mut app.settings.ui.tag_panel_fields[idx];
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
        app.settings.ui.tag_panel_fields.swap(a, b);
        app.editor.sync_needed = true;
    }
    if let Some(idx) = remove_idx {
        app.settings.ui.tag_panel_fields.remove(idx);
        app.editor.sync_needed = true;
    }
}

