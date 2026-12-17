use std::collections::HashSet;

use eframe::egui;

use crate::core::actions::{
    ActionGroup, CaseMode, FieldTarget, apply_action_group, apply_batch_action,
    default_action_groups, preview_batch_action,
};
use crate::core::i18n::Strings;
use crate::core::model::FieldKey;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, BatchTab, KrateApp};

pub fn show_batch_actions(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_single = false;
    let mut should_apply_group: Option<ActionGroup> = None;

    egui::Window::new(s.dlg_batch_title)
        .open(&mut open)
        .default_width(720.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Case, s.tab_case);
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Trim, s.tab_trim);
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Regex, s.tab_regex);
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Format, s.tab_format);
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Groups, s.tab_groups);
            });
            ui.separator();

            if app.dialogs.batch_tab == BatchTab::Groups {
                show_action_groups_tab(app, s, ui, &mut should_apply_group);
                return;
            }

            match app.dialogs.batch_tab {
                BatchTab::Case => {
                    render_target_combo(ui, s, s.lbl_target_field, &mut app.dialogs.batch_target);
                    ui.horizontal_wrapped(|ui| {
                        for mode in [
                            CaseMode::TitleCase,
                            CaseMode::Upper,
                            CaseMode::Lower,
                            CaseMode::SentenceCase,
                        ] {
                            ui.radio_value(
                                &mut app.dialogs.batch_case_mode,
                                mode,
                                s.case_mode_label(mode),
                            );
                        }
                    });
                }
                BatchTab::Trim => {
                    render_target_combo(ui, s, s.lbl_target_field, &mut app.dialogs.batch_target);
                    ui.checkbox(
                        &mut app.dialogs.batch_collapse_spaces,
                        s.lbl_collapse_spaces,
                    );
                }
                BatchTab::Regex => {
                    render_target_combo(ui, s, s.lbl_target_field, &mut app.dialogs.batch_target);
                    egui::Grid::new("regex_inputs").num_columns(2).show(ui, |ui| {
                        ui.label(s.lbl_regex_pattern);
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.batch_regex_pattern)
                                .desired_width(340.0)
                                .hint_text(s.lbl_regex_hint),
                        );
                        ui.end_row();
                        ui.label(s.lbl_regex_replacement);
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.batch_regex_replacement)
                                .desired_width(340.0),
                        );
                        ui.end_row();
                    });
                    ui.checkbox(&mut app.dialogs.batch_regex_case_insensitive, s.lbl_regex_ci);
                }
                BatchTab::Format => {
                    ui.horizontal(|ui| {
                        ui.label(s.lbl_target_field);
                        egui::ComboBox::from_id_salt("format_target_combo")
                            .selected_text(s.field_label(app.dialogs.batch_format_target))
                            .show_ui(ui, |ui| {
                                for k in FieldKey::ALL {
                                    ui.selectable_value(
                                        &mut app.dialogs.batch_format_target,
                                        k,
                                        s.field_label(k),
                                    );
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label(s.lbl_format_pattern);
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.batch_format_template)
                                .desired_width(340.0),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(s.lbl_examples);
                        if ui.small_button("%artist% -> Album Artist").clicked() {
                            app.dialogs.batch_format_target = FieldKey::AlbumArtist;
                            app.dialogs.batch_format_template = "%artist%".to_string();
                        }
                        if ui
                            .small_button("$if(%albumartist%,%albumartist%,%artist%)")
                            .clicked()
                        {
                            app.dialogs.batch_format_target = FieldKey::AlbumArtist;
                            app.dialogs.batch_format_template =
                                "$if(%albumartist%,%albumartist%,%artist%)".to_string();
                        }
                    });
                }
                BatchTab::Groups => unreachable!(),
            }

            ui.separator();
            let action = app.dialogs.current_batch_action();
            let targets = app.target_tracks_for_tool();
            match preview_batch_action(&targets, &action) {
                Ok(changes) => {
                    ui.label(format!("Live preview ({} field changes):", changes.len()));
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        egui::Grid::new("batch_preview_grid")
                            .striped(true)
                            .num_columns(4)
                            .show(ui, |ui| {
                                ui.strong(s.col_file);
                                ui.strong(s.col_field);
                                ui.strong(s.col_old);
                                ui.strong(s.col_new);
                                ui.end_row();
                                for ch in changes.iter().take(150) {
                                    ui.label(&ch.file_name);
                                    ui.label(s.field_label(ch.field));
                                    ui.label(&ch.old_value);
                                    ui.label(
                                        egui::RichText::new(&ch.new_value)
                                            .color(egui::Color32::from_rgb(100, 200, 130)),
                                    );
                                    ui.end_row();
                                }
                            });
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !changes.is_empty(),
                                egui::Button::new(format!("{} ({})", s.btn_apply, changes.len())),
                            )
                            .clicked()
                        {
                            should_apply_single = true;
                        }
                        if ui
                            .button(s.btn_add_to_chain)
                            .on_hover_text(s.tip_add_to_chain)
                            .clicked()
                        {
                            app.dialogs.draft_group_actions.push(action.clone());
                            app.dialogs.batch_tab = BatchTab::Groups;
                        }
                        if ui.button(s.btn_close).clicked() {
                            app.dialogs.active = ActiveDialog::None;
                        }
                    });
                }
                Err(err) => {
                    ui.label(
                        egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)),
                    );
                }
            }
        });

    if should_apply_single {
        let action = app.dialogs.current_batch_action();
        let target_ids: Vec<u64> = app.target_tracks_for_tool().iter().map(|t| t.id).collect();
        let id_set: HashSet<u64> = target_ids.iter().copied().collect();
        let before = app.capture_snapshots(&target_ids);
        match apply_batch_action(&mut app.tracks, &id_set, &action) {
            Ok(count) => {
                app.push_tag_history(s.hist_batch, before, None);
                app.editor_sync_needed = true;
                app.view_dirty = true;
                app.sort_needed = true;
                app.status_message =
                    format!("Batch Action: {count} field(s) updated (Ctrl+S to save).");
                app.dialogs.active = ActiveDialog::None;
            }
            Err(err) => {
                app.dialogs.batch_error = Some(err);
            }
        }
    } else if let Some(group) = should_apply_group {
        let target_ids: Vec<u64> = app.target_tracks_for_tool().iter().map(|t| t.id).collect();
        let id_set: HashSet<u64> = target_ids.iter().copied().collect();
        let before = app.capture_snapshots(&target_ids);
        match apply_action_group(&mut app.tracks, &id_set, &group) {
            Ok(count) => {
                app.push_tag_history(
                    format!("{} {}", s.hist_action_group_prefix, group.name),
                    before,
                    None,
                );
                app.editor_sync_needed = true;
                app.view_dirty = true;
                app.sort_needed = true;
                app.status_message = format!(
                    "Action Group ('{}'): {count} field change(s) applied.",
                    group.name
                );
                app.dialogs.active = ActiveDialog::None;
            }
            Err(err) => {
                app.dialogs.batch_error = Some(err);
            }
        }
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_action_groups_tab(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    should_apply_group: &mut Option<ActionGroup>,
) {
    let groups_len = app.settings.action_groups.len();
    if app.dialogs.selected_group_idx >= groups_len && groups_len > 0 {
        app.dialogs.selected_group_idx = groups_len - 1;
    }

    ui.columns(2, |cols| {
        cols[0].strong(s.grp_saved_chains);
        egui::ScrollArea::vertical()
            .id_salt("action_groups_list")
            .max_height(210.0)
            .show(&mut cols[0], |ui| {
                for (idx, grp) in app.settings.action_groups.iter().enumerate() {
                    if ui
                        .selectable_label(app.dialogs.selected_group_idx == idx, &grp.name)
                        .clicked()
                    {
                        app.dialogs.selected_group_idx = idx;
                    }
                }
            });

        cols[0].horizontal(|ui| {
            if ui
                .add_enabled(groups_len > 0, egui::Button::new(s.grp_run))
                .clicked()
            {
                *should_apply_group =
                    Some(app.settings.action_groups[app.dialogs.selected_group_idx].clone());
            }
            if ui
                .add_enabled(groups_len > 1, egui::Button::new(s.grp_delete))
                .clicked()
            {
                app.settings
                    .action_groups
                    .remove(app.dialogs.selected_group_idx);
                if app.dialogs.selected_group_idx >= app.settings.action_groups.len() {
                    app.dialogs.selected_group_idx =
                        app.settings.action_groups.len().saturating_sub(1);
                }
            }
            if ui.small_button(s.grp_defaults).clicked() {
                app.settings.action_groups = default_action_groups();
                app.dialogs.selected_group_idx = 0;
            }
        });

        cols[1].strong(s.grp_steps_builder);
        if let Some(grp) = app.settings.action_groups.get(app.dialogs.selected_group_idx) {
            cols[1].label(egui::RichText::new(s.grp_selected_steps).small());
            for (i, act) in grp.actions.iter().enumerate() {
                cols[1].label(format!("{}. {}", i + 1, s.describe_action(act)));
            }
        }
        cols[1].separator();
        cols[1].label(egui::RichText::new(s.grp_draft_steps).small());
        let mut remove_draft_idx: Option<usize> = None;
        for (i, act) in app.dialogs.draft_group_actions.iter().enumerate() {
            cols[1].horizontal(|ui| {
                ui.label(format!("{}. {}", i + 1, s.describe_action(act)));
                if small_icon_button(ui, IconKind::Clear, true).clicked() {
                    remove_draft_idx = Some(i);
                }
            });
        }
        if let Some(idx) = remove_draft_idx {
            app.dialogs.draft_group_actions.remove(idx);
        }

        cols[1].horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.draft_group_name)
                    .desired_width(180.0)
                    .hint_text(s.grp_new_name_hint),
            );
            let can_save = !app.dialogs.draft_group_name.trim().is_empty()
                && !app.dialogs.draft_group_actions.is_empty();
            if ui
                .add_enabled(can_save, egui::Button::new(s.grp_save_btn))
                .clicked()
            {
                let grp = ActionGroup {
                    name: app.dialogs.draft_group_name.trim().to_string(),
                    actions: std::mem::take(&mut app.dialogs.draft_group_actions),
                };
                app.dialogs.draft_group_name.clear();
                app.settings.action_groups.push(grp);
                app.dialogs.selected_group_idx = app.settings.action_groups.len() - 1;
            }
        });
    });

    if let Some(err) = &app.dialogs.batch_error {
        ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
    }
}

fn render_target_combo(
    ui: &mut egui::Ui,
    s: &Strings,
    label: &str,
    target: &mut FieldTarget,
) {
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt("batch_field_target")
            .selected_text(s.field_target_label(*target))
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    target,
                    FieldTarget::AllTextFields,
                    s.field_target_label(FieldTarget::AllTextFields),
                );
                for k in FieldKey::ALL {
                    ui.selectable_value(target, FieldTarget::Single(k), s.field_label(k));
                }
            });
    });
}
