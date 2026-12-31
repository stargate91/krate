use eframe::egui;

use crate::core::settings::{
    FieldSize, TagInputKind, TagPanelFieldDef, default_tag_panel_fields,
};
use crate::ui::KrateApp;
use crate::ui::dialogs::{dialog_footer, render_mp3tag_field_combo};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical_fill;

fn render_kind_combo(
    id: impl std::hash::Hash + std::fmt::Debug,
    kind: &mut TagInputKind,
    width: f32,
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
        .width(width)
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
    width: f32,
    ui: &mut egui::Ui,
) {
    let selected = match size {
        FieldSize::Full => "Full",
        FieldSize::Half => "Half",
        FieldSize::Small => "Small",
    };
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(selected)
        .show_ui(ui, |ui| {
            ui.selectable_value(size, FieldSize::Full, "Full");
            ui.selectable_value(size, FieldSize::Half, "Half");
            ui.selectable_value(size, FieldSize::Small, "Small");
        });
}

pub(super) fn show_tag_panel_tab(app: &mut KrateApp, ctx: &egui::Context, ui: &mut egui::Ui) {
    let len = app.settings.ui.tag_panel_fields.len();
    let mut swap_action: Option<(usize, usize)> = None;
    let mut remove_idx: Option<usize> = None;
    let mut open_edit_modal: Option<Option<usize>> = None;

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Tag Panel");
        ui.add_space(4.0);

        ui.horizontal_top(|ui| {
            let list_w = (ui.available_width() - 36.0).max(220.0);
            let list_h = 260.0;
            ui.allocate_ui_with_layout(
                egui::vec2(list_w, list_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let inner_h = (list_h - 14.0).max(160.0);
                        krate_scroll_vertical_fill(ui, "tag_panel_fields_scroll", inner_h, |ui| {
                            ui.with_layout(
                                egui::Layout::top_down_justified(egui::Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    for idx in 0..len {
                                        let f = &mut app.settings.ui.tag_panel_fields[idx];
                                        let selected = app.dialogs.options.tp_selected == Some(idx);
                                        ui.horizontal(|ui| {
                                            if ui.checkbox(&mut f.visible, "").changed() {
                                                app.editor.sync_needed = true;
                                            }
                                            let resp = ui.selectable_label(selected, &f.label);
                                            if resp.clicked() {
                                                app.dialogs.options.tp_selected = Some(idx);
                                            }
                                            if resp.double_clicked() {
                                                app.dialogs.options.tp_selected = Some(idx);
                                                open_edit_modal = Some(Some(idx));
                                            }
                                        });
                                    }
                                },
                            );
                        });
                    });
                },
            );

            let sel = app.dialogs.options.tp_selected.filter(|&i| i < len);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if small_icon_button(ui, IconKind::Plus, true)
                    .on_hover_text("Add field...")
                    .clicked()
                {
                    open_edit_modal = Some(None);
                }
                if small_icon_button(ui, IconKind::Edit, sel.is_some())
                    .on_hover_text("Edit field...")
                    .clicked()
                    && let Some(i) = sel
                {
                    open_edit_modal = Some(Some(i));
                }
                if small_icon_button(ui, IconKind::Clear, sel.is_some())
                    .on_hover_text("Remove selected field")
                    .clicked()
                {
                    remove_idx = sel;
                }
                ui.add_space(12.0);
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
            ui.menu_button("Utils", |ui| {
                if ui.button("Reset Defaults").clicked() {
                    app.settings.ui.tag_panel_fields = default_tag_panel_fields();
                    app.dialogs.options.tp_selected = None;
                    app.editor.sync_needed = true;
                    ui.close();
                }
            });
            ui.add_space(8.0);
            ui.checkbox(
                &mut app.settings.io.display_cover_art_in_tag_panel,
                "Display cover art",
            );
        });
    });

    if let Some((a, b)) = swap_action {
        app.settings.ui.tag_panel_fields.swap(a, b);
        app.dialogs.options.tp_selected = Some(b);
        app.editor.sync_needed = true;
    }
    if let Some(idx) = remove_idx {
        app.settings.ui.tag_panel_fields.remove(idx);
        app.dialogs.options.tp_selected = None;
        app.editor.sync_needed = true;
    }

    if let Some(target_idx) = open_edit_modal {
        app.dialogs.options.tp_modal_open = true;
        app.dialogs.options.tp_editing_idx = target_idx;
        if let Some(i) = target_idx
            && let Some(f) = app.settings.ui.tag_panel_fields.get(i)
        {
            app.dialogs.options.tp_new_field = f.field_name.clone();
            app.dialogs.options.tp_new_label = f.label.clone();
            app.dialogs.options.tp_new_default = f.default_value.clone();
            app.dialogs.options.tp_new_kind = f.kind;
            app.dialogs.options.tp_new_size = f.size;
            app.dialogs.options.tp_new_rows = f.desired_rows;
        } else {
            app.dialogs.options.tp_new_field.clear();
            app.dialogs.options.tp_new_label.clear();
            app.dialogs.options.tp_new_default = "<keep>".to_string();
            app.dialogs.options.tp_new_kind = TagInputKind::Text;
            app.dialogs.options.tp_new_size = FieldSize::Full;
            app.dialogs.options.tp_new_rows = 2;
        }
    }

    if app.dialogs.options.tp_modal_open {
        show_edit_field_modal(app, ctx);
    }
}

fn show_edit_field_modal(app: &mut KrateApp, ctx: &egui::Context) {
    let mut open = true;
    let mut save = false;
    let mut cancel = false;
    let title = if app.dialogs.options.tp_editing_idx.is_some() {
        "Edit field..."
    } else {
        "Add field..."
    };

    egui::Window::new(title)
        .id(egui::Id::unique("opt_tag_panel_edit_field_modal"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            let modal_w = 316.0;
            let col_gap = 12.0;
            let half_w = (modal_w - col_gap) * 0.5;
            ui.set_width(modal_w);
            ui.spacing_mut().item_spacing.y = 4.0;

            ui.label("Field:");
            render_mp3tag_field_combo(
                ui,
                "tp_modal_field_combo",
                modal_w,
                &mut app.dialogs.options.tp_new_field,
                &[],
                "e.g. TITLE, BPM, DISCNUMBER",
            );
            ui.add_space(2.0);

            ui.label("Name:");
            ui.add_sized(
                egui::vec2(modal_w, 22.0),
                egui::TextEdit::singleline(&mut app.dialogs.options.tp_new_label)
                    .hint_text("e.g. &Title"),
            );
            ui.add_space(2.0);

            ui.label("Default value:");
            render_mp3tag_field_combo(
                ui,
                "tp_modal_default_combo",
                modal_w,
                &mut app.dialogs.options.tp_new_default,
                &["<keep>", "<blank>"],
                "<keep>",
            );
            ui.add_space(4.0);

            egui::Grid::new("tp_modal_type_size_grid")
                .num_columns(2)
                .spacing([col_gap, 4.0])
                .show(ui, |ui| {
                    ui.label("Type:");
                    ui.label("Size of field:");
                    ui.end_row();

                    render_kind_combo(
                        "tp_modal_kind",
                        &mut app.dialogs.options.tp_new_kind,
                        half_w,
                        ui,
                    );
                    render_size_combo(
                        "tp_modal_size",
                        &mut app.dialogs.options.tp_new_size,
                        half_w,
                        ui,
                    );
                    ui.end_row();
                });

            if app.dialogs.options.tp_new_kind == TagInputKind::Multiline {
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label("Lines:");
                    ui.add(egui::DragValue::new(&mut app.dialogs.options.tp_new_rows).range(1..=12));
                });
            }

            ui.add_space(6.0);
            ui.separator();
            let can_ok = !app.dialogs.options.tp_new_field.trim().is_empty()
                && !app.dialogs.options.tp_new_label.trim().is_empty();
            ui.allocate_ui(egui::vec2(modal_w, 26.0), |ui| {
                dialog_footer(ui, |ui| {
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                    if ui.add_enabled(can_ok, egui::Button::new("OK")).clicked() {
                        save = true;
                    }
                });
            });
        });

    if save {
        let def = TagPanelFieldDef {
            label: app.dialogs.options.tp_new_label.trim().to_string(),
            field_name: app.dialogs.options.tp_new_field.trim().to_ascii_uppercase(),
            kind: app.dialogs.options.tp_new_kind,
            size: app.dialogs.options.tp_new_size,
            visible: true,
            desired_rows: app.dialogs.options.tp_new_rows.max(1),
            default_value: app.dialogs.options.tp_new_default.trim().to_string(),
        };
        if let Some(i) = app.dialogs.options.tp_editing_idx
            && let Some(slot) = app.settings.ui.tag_panel_fields.get_mut(i)
        {
            let prev_vis = slot.visible;
            *slot = def;
            slot.visible = prev_vis;
        } else {
            app.settings.ui.tag_panel_fields.push(def);
            app.dialogs.options.tp_selected =
                Some(app.settings.ui.tag_panel_fields.len().saturating_sub(1));
        }
        app.editor.sync_needed = true;
        app.dialogs.options.tp_modal_open = false;
    } else if cancel || !open {
        app.dialogs.options.tp_modal_open = false;
    }
}
