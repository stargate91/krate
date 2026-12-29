mod cover_panel;
mod state;

use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::FieldKey;
use crate::ui::dialogs::{common_extended_field_suggestions, dialog_footer};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical;
use crate::ui::{ActiveDialog, KrateApp};

use cover_panel::render_extended_cover_panel;
use state::apply_extended_changes;

pub use state::ExtendedTagsDialogState;

pub fn show_extended_tags(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply = false;
    let mut nav_delta: Option<isize> = None;

    let win_title = if app.dialogs.extended.header_title.is_empty() {
        format!(
            "{} ({} file(s))",
            s.dlg_ext_title,
            app.dialogs.extended.target_ids.len()
        )
    } else {
        format!("{} — {}", s.dlg_ext_title, app.dialogs.extended.header_title)
    };

    egui::Window::new(win_title)
        .id(egui::Id::unique("extended_tags_window"))
        .open(&mut open)
        .default_width(860.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.dialogs.extended.tab, 0, s.dlg_ext_fields_tab);
                ui.selectable_value(&mut app.dialogs.extended.tab, 1, s.dlg_ext_lyrics_tab);
                if app.dialogs.extended.tab == 0 {
                    ui.separator();
                    ui.checkbox(
                        &mut app.dialogs.extended.show_empty_standard,
                        "Show empty standard fields",
                    );
                }
            });
            ui.separator();

            let multi_sel = app.dialogs.extended.target_ids.len() > 1;
            let show_empty = app.dialogs.extended.show_empty_standard;

            ui.columns(2, |cols| {
                if app.dialogs.extended.tab == 0 {
                    render_fields_tab(&mut app.dialogs.extended, s, &mut cols[0], multi_sel, show_empty);
                } else {
                    let mut te = egui::TextEdit::multiline(&mut app.dialogs.extended.lyrics)
                        .desired_width(f32::INFINITY)
                        .desired_rows(15);
                    if app.dialogs.extended.lyrics_keep {
                        te = te.hint_text("<keep> (lyrics differ across selected tracks)");
                    }
                    if cols[0].add(te).changed() {
                        app.dialogs.extended.lyrics_keep = false;
                    }
                }

                render_extended_cover_panel(&mut app.dialogs.extended, ctx, &mut cols[1]);
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .button("<< Prev")
                    .on_hover_text("Apply changes and move to previous track")
                    .clicked()
                {
                    nav_delta = Some(-1);
                }
                if ui
                    .button(">> Next")
                    .on_hover_text("Apply changes and move to next track")
                    .clicked()
                {
                    nav_delta = Some(1);
                }
                dialog_footer(ui, |ui| {
                    if ui.button(s.btn_close).clicked() {
                        app.dialogs.active = ActiveDialog::None;
                    }
                    if ui.button(s.btn_apply).clicked() {
                        should_apply = true;
                    }
                });
            });
        });

    render_edit_field_popup(&mut app.dialogs.extended, s, ctx);

    if let Some(delta) = nav_delta {
        apply_extended_changes(app);
        app.step_extended_tags_target(delta);
    } else if should_apply {
        apply_extended_changes(app);
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn render_fields_tab(
    ext: &mut ExtendedTagsDialogState,
    s: &Strings,
    ui: &mut egui::Ui,
    multi_sel: bool,
    show_empty: bool,
) {
    ui.label(
        egui::RichText::new(s.dlg_ext_multi_hint)
            .small()
            .color(ui.visuals().weak_text_color()),
    );
    ui.add_space(4.0);

    let keys: Vec<String> = ext
        .buffers
        .iter()
        .filter(|(k, v)| {
            k.as_str() != "UNSYNCEDLYRICS"
                && !ext.removed.contains(*k)
                && (show_empty
                    || !v.is_empty()
                    || ext.keep.get(*k).copied().unwrap_or(false)
                    || FieldKey::from_name(k).is_none())
        })
        .map(|(k, _)| k.clone())
        .collect();

    let mut to_remove: Option<String> = None;
    let mut to_dup: Option<String> = None;

    krate_scroll_vertical(ui, "extended_fields_scroll", Some(300.0), |ui| {
            egui::Grid::new("extended_fields_grid")
                .striped(true)
                .num_columns(3)
                .show(ui, |ui| {
                    ui.strong(s.dlg_ext_field_name);
                    ui.strong(s.dlg_ext_field_value);
                    ui.label("");
                    ui.end_row();

                    for key in &keys {
                        let is_keep = ext.keep.get(key).copied().unwrap_or(false);
                        ui.label(egui::RichText::new(key).monospace().strong());
                        if let Some(buf) = ext.buffers.get_mut(key) {
                            let mut te = egui::TextEdit::singleline(buf).desired_width(220.0);
                            if is_keep {
                                te = te.hint_text("<keep>");
                            }
                            if ui.add(te).changed() {
                                ext.keep.insert(key.clone(), false);
                            }
                        }
                        ui.horizontal(|ui| {
                            if ui
                                .small_button("Edit")
                                .on_hover_text("Multiline editor / rename field")
                                .clicked()
                            {
                                ext.edit_popup_orig_key = Some(key.clone());
                                ext.edit_popup_name = key.clone();
                                ext.edit_popup_value = ext.buffers.get(key).cloned().unwrap_or_default();
                            }
                            if ui
                                .small_button("+")
                                .on_hover_text("Duplicate / append multi-value (\\\\)")
                                .clicked()
                            {
                                to_dup = Some(key.clone());
                            }
                            if multi_sel
                                && !is_keep
                                && ui
                                    .small_button("<keep>")
                                    .on_hover_text("Revert field to <keep>")
                                    .clicked()
                            {
                                ext.keep.insert(key.clone(), true);
                                ext.buffers.insert(key.clone(), String::new());
                            }
                            if small_icon_button(ui, IconKind::Clear, true)
                                .on_hover_text(s.dlg_ext_remove_field)
                                .clicked()
                            {
                                to_remove = Some(key.clone());
                            }
                        });
                        ui.end_row();
                    }
                });
        });

    if let Some(dk) = to_dup
        && let Some(cur) = ext.buffers.get_mut(&dk)
    {
        if cur.is_empty() {
            cur.push_str("Value");
        } else {
            let first = cur
                .split(r"\\")
                .next()
                .unwrap_or(cur.as_str())
                .trim()
                .to_string();
            cur.push_str(r"\\");
            cur.push_str(&first);
        }
        ext.keep.insert(dk, false);
    }
    if let Some(rm_key) = to_remove {
        ext.removed.insert(rm_key.clone());
        ext.buffers.insert(rm_key.clone(), String::new());
        ext.keep.insert(rm_key, false);
    }

    ui.separator();
    ui.strong(s.dlg_ext_add_field);
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("ext_field_preset")
            .width(120.0)
            .selected_text(if ext.new_field.is_empty() {
                s.dlg_ext_field_name
            } else {
                ext.new_field.as_str()
            })
            .show_ui(ui, |ui| {
                for &name in common_extended_field_suggestions() {
                    if ui.selectable_label(false, name).clicked() {
                        ext.new_field = name.to_string();
                    }
                }
            });
        ui.add(
            egui::TextEdit::singleline(&mut ext.new_field)
                .desired_width(105.0)
                .hint_text("FIELD_NAME"),
        );
        ui.add(
            egui::TextEdit::singleline(&mut ext.new_value)
                .desired_width(135.0)
                .hint_text(s.dlg_ext_field_value),
        );
        let normalized = ext.new_field.trim().to_ascii_uppercase();
        if ui
            .add_enabled(!normalized.is_empty(), egui::Button::new(s.dlg_ext_btn_add))
            .clicked()
        {
            ext.removed.remove(&normalized);
            ext.buffers.insert(normalized.clone(), ext.new_value.clone());
            ext.keep.insert(normalized, false);
            ext.new_field.clear();
            ext.new_value.clear();
        }
    });
}

fn render_edit_field_popup(ext: &mut ExtendedTagsDialogState, s: &Strings, ctx: &egui::Context) {
    let Some(orig_key) = ext.edit_popup_orig_key.clone() else {
        return;
    };
    let mut pop_open = true;
    let mut save_pop = false;
    egui::Window::new(format!("Edit Field: {orig_key}"))
        .open(&mut pop_open)
        .default_width(480.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Field name:");
                ui.add(egui::TextEdit::singleline(&mut ext.edit_popup_name).desired_width(220.0));
            });
            ui.label("Value (use \\\\ for multi-value items):");
            ui.add(
                egui::TextEdit::multiline(&mut ext.edit_popup_value)
                    .desired_width(f32::INFINITY)
                    .desired_rows(8),
            );
            dialog_footer(ui, |ui| {
                if ui.button(s.btn_close).clicked() {
                    ext.edit_popup_orig_key = None;
                }
                let valid_name = !ext.edit_popup_name.trim().is_empty();
                if ui.add_enabled(valid_name, egui::Button::new("OK")).clicked() {
                    save_pop = true;
                }
            });
        });
    if save_pop {
        let new_key = ext.edit_popup_name.trim().to_ascii_uppercase();
        if !new_key.is_empty() {
            if new_key != orig_key {
                ext.removed.insert(orig_key.clone());
                ext.buffers.insert(orig_key, String::new());
            }
            ext.removed.remove(&new_key);
            ext.buffers.insert(new_key.clone(), ext.edit_popup_value.clone());
            ext.keep.insert(new_key, false);
        }
        ext.edit_popup_orig_key = None;
    } else if !pop_open {
        ext.edit_popup_orig_key = None;
    }
}

