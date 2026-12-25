use eframe::egui;

use crate::core::actions::{
    ActionGroup, BatchAction, CaseMode, CoverBatchAction, CoverExportOverwrite, FieldTarget,
    default_action_groups, default_actions_dir, delete_action_group_mta, format_mta_ini,
    parse_mta_ini, preview_action_group, sync_action_group_mta,
};
use crate::core::cover_ops::CoverTargetFormat;
use crate::core::export::PlaylistFormat;
use crate::core::i18n::Strings;
use crate::core::model::CoverKind;
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};

use super::action_editor::{PatternFieldCtx, render_batch_action_editor};
use super::{BatchTab, CleanupOp, CoverBatchOp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QuickActionChoice {
    AdjustCover,
    CaseConversion,
    ConvertCodepage,
    Export,
    ExportCoverToFile,
    FormatValue,
    GeneratePlaylists,
    GuessValues,
    ImportCoverFromFile,
    ImportTextFile,
    MergeDuplicateFields,
    RemoveDuplicateFields,
    RemoveFields,
    RemoveFieldsExcept,
    Replace,
    ReplaceWithRegex,
    SetCoverProperties,
    SplitFieldBySeparator,
    TrimWhitespace,
}

impl QuickActionChoice {
    pub(super) const ALL: [Self; 19] = [
        Self::AdjustCover,
        Self::CaseConversion,
        Self::ConvertCodepage,
        Self::Export,
        Self::ExportCoverToFile,
        Self::FormatValue,
        Self::GeneratePlaylists,
        Self::GuessValues,
        Self::ImportCoverFromFile,
        Self::ImportTextFile,
        Self::MergeDuplicateFields,
        Self::RemoveDuplicateFields,
        Self::RemoveFields,
        Self::RemoveFieldsExcept,
        Self::Replace,
        Self::ReplaceWithRegex,
        Self::SetCoverProperties,
        Self::SplitFieldBySeparator,
        Self::TrimWhitespace,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::AdjustCover => "Adjust cover",
            Self::CaseConversion => "Case conversion",
            Self::ConvertCodepage => "Convert codepage",
            Self::Export => "Export",
            Self::ExportCoverToFile => "Export cover to file",
            Self::FormatValue => "Format value",
            Self::GeneratePlaylists => "Generate playlists",
            Self::GuessValues => "Guess values",
            Self::ImportCoverFromFile => "Import cover from file",
            Self::ImportTextFile => "Import text file",
            Self::MergeDuplicateFields => "Merge duplicate fields",
            Self::RemoveDuplicateFields => "Remove duplicate fields",
            Self::RemoveFields => "Remove fields",
            Self::RemoveFieldsExcept => "Remove fields except",
            Self::Replace => "Replace",
            Self::ReplaceWithRegex => "Replace with regular expression",
            Self::SetCoverProperties => "Set cover properties",
            Self::SplitFieldBySeparator => "Split field by separator",
            Self::TrimWhitespace => "Trim whitespace",
        }
    }

    pub(super) fn from_state(b: &super::BatchDialogState) -> Self {
        match b.tab {
            BatchTab::Case | BatchTab::Groups => Self::CaseConversion,
            BatchTab::Trim => Self::TrimWhitespace,
            BatchTab::SimpleReplace => Self::Replace,
            BatchTab::Regex => Self::ReplaceWithRegex,
            BatchTab::Format => Self::FormatValue,
            BatchTab::Guess => Self::GuessValues,
            BatchTab::Codepage => Self::ConvertCodepage,
            BatchTab::ImportText => Self::ImportTextFile,
            BatchTab::Cleanup => match b.cleanup_op() {
                CleanupOp::SplitField => Self::SplitFieldBySeparator,
                CleanupOp::MergeDuplicate => Self::MergeDuplicateFields,
                CleanupOp::RemoveDuplicate => Self::RemoveDuplicateFields,
                CleanupOp::RemoveFields => Self::RemoveFields,
                CleanupOp::RemoveFieldsExcept => Self::RemoveFieldsExcept,
            },
            BatchTab::CoverActions => match b.cover_op() {
                CoverBatchOp::ImportFromFile => Self::ImportCoverFromFile,
                CoverBatchOp::ExportToFile => Self::ExportCoverToFile,
                CoverBatchOp::AdjustCover => Self::AdjustCover,
                CoverBatchOp::SetProperties => Self::SetCoverProperties,
            },
            BatchTab::ExportPlaylist => {
                if b.export_is_playlist {
                    Self::GeneratePlaylists
                } else {
                    Self::Export
                }
            }
        }
    }

    pub(super) fn apply_to_state(self, b: &mut super::BatchDialogState) {
        match self {
            Self::AdjustCover => {
                b.tab = BatchTab::CoverActions;
                b.set_cover_op(CoverBatchOp::AdjustCover);
            }
            Self::CaseConversion => b.tab = BatchTab::Case,
            Self::ConvertCodepage => b.tab = BatchTab::Codepage,
            Self::Export => {
                b.tab = BatchTab::ExportPlaylist;
                b.export_is_playlist = false;
            }
            Self::ExportCoverToFile => {
                b.tab = BatchTab::CoverActions;
                b.set_cover_op(CoverBatchOp::ExportToFile);
            }
            Self::FormatValue => b.tab = BatchTab::Format,
            Self::GeneratePlaylists => {
                b.tab = BatchTab::ExportPlaylist;
                b.export_is_playlist = true;
            }
            Self::GuessValues => b.tab = BatchTab::Guess,
            Self::ImportCoverFromFile => {
                b.tab = BatchTab::CoverActions;
                b.set_cover_op(CoverBatchOp::ImportFromFile);
            }
            Self::ImportTextFile => b.tab = BatchTab::ImportText,
            Self::MergeDuplicateFields => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::MergeDuplicate);
            }
            Self::RemoveDuplicateFields => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::RemoveDuplicate);
            }
            Self::RemoveFields => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::RemoveFields);
            }
            Self::RemoveFieldsExcept => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::RemoveFieldsExcept);
            }
            Self::Replace => b.tab = BatchTab::SimpleReplace,
            Self::ReplaceWithRegex => b.tab = BatchTab::Regex,
            Self::SetCoverProperties => {
                b.tab = BatchTab::CoverActions;
                b.set_cover_op(CoverBatchOp::SetProperties);
            }
            Self::SplitFieldBySeparator => {
                b.tab = BatchTab::Cleanup;
                b.set_cleanup_op(CleanupOp::SplitField);
            }
            Self::TrimWhitespace => b.tab = BatchTab::Trim,
        }
    }
}

pub(super) fn default_action_for_choice(choice: QuickActionChoice) -> BatchAction {
    match choice {
        QuickActionChoice::AdjustCover => BatchAction::Cover(CoverBatchAction::AdjustCover {
            max_dim: Some(1000),
            target_format: CoverTargetFormat::Jpeg,
            quality: 90,
            max_size_kb: None,
            filter_kind: None,
        }),
        QuickActionChoice::CaseConversion => BatchAction::ChangeCaseCustom {
            target: FieldTarget::AllTextFields,
            mode: CaseMode::TitleCase,
            word_delimiters: String::new(),
            preserve_uppercase: false,
            sentence_first_only: false,
        },
        QuickActionChoice::ConvertCodepage => BatchAction::ConvertCodepage {
            target: FieldTarget::AllTextFields,
            codepage: "windows-1250".to_string(),
        },
        QuickActionChoice::Export => BatchAction::ExportStep {
            script: "%track%\t%artist%\t%title%\n".to_string(),
            output_path_pattern: "export.txt".to_string(),
            append: false,
            one_file_per_dir: false,
        },
        QuickActionChoice::ExportCoverToFile => BatchAction::Cover(CoverBatchAction::ExportToFile {
            pattern: "folder".to_string(),
            filter_kind: None,
            export_all: false,
            overwrite_mode: CoverExportOverwrite::Rename,
            skip_duplicates: false,
        }),
        QuickActionChoice::FormatValue => BatchAction::FormatAnyField {
            field_name: "ALBUMARTIST".to_string(),
            template: "%artist%".to_string(),
            pad_track: true,
        },
        QuickActionChoice::GeneratePlaylists => BatchAction::GeneratePlaylistStep {
            template_path: "%album%.m3u8".to_string(),
            format: PlaylistFormat::M3u8,
            relative_paths: true,
            title_template: "%artist% - %title%".to_string(),
            sort_pattern: String::new(),
            no_create_dirs: false,
        },
        QuickActionChoice::GuessValues => BatchAction::GuessValues {
            source_template: "%title%".to_string(),
            target_pattern: "%artist% - %title%".to_string(),
        },
        QuickActionChoice::ImportCoverFromFile => {
            BatchAction::Cover(CoverBatchAction::ImportFromFile {
                pattern: "folder.jpg".to_string(),
                pic_type: CoverKind::Front,
                delete_existing: false,
            })
        }
        QuickActionChoice::ImportTextFile => BatchAction::ImportTextFile {
            target_field: "UNSYNCEDLYRICS".to_string(),
            file_pattern: "%artist% - %title%.txt".to_string(),
        },
        QuickActionChoice::MergeDuplicateFields => BatchAction::MergeDuplicateFields {
            field_name: "GENRE".to_string(),
            separator: "; ".to_string(),
            remove_duplicates: true,
        },
        QuickActionChoice::RemoveDuplicateFields => {
            BatchAction::RemoveDuplicateFields { field_name: None }
        }
        QuickActionChoice::RemoveFields => BatchAction::RemoveFields {
            fields: vec!["COMMENT".to_string()],
        },
        QuickActionChoice::RemoveFieldsExcept => BatchAction::RemoveFieldsExcept {
            keep_fields: vec![
                "TITLE".to_string(),
                "ARTIST".to_string(),
                "ALBUM".to_string(),
                "PICTURE".to_string(),
            ],
        },
        QuickActionChoice::Replace => BatchAction::SimpleReplace {
            target: FieldTarget::AllTextFields,
            find: String::new(),
            replace: String::new(),
            case_sensitive: false,
            whole_words: false,
        },
        QuickActionChoice::ReplaceWithRegex => BatchAction::RegexReplace {
            target: FieldTarget::AllTextFields,
            pattern: String::new(),
            replacement: String::new(),
            case_insensitive: true,
            whole_words: false,
        },
        QuickActionChoice::SetCoverProperties => {
            BatchAction::Cover(CoverBatchAction::SetCoverProperties {
                pic_type: CoverKind::Front,
                description: None,
                update_type: true,
                filter_kind: None,
            })
        }
        QuickActionChoice::SplitFieldBySeparator => BatchAction::SplitFieldBySeparator {
            field_name: "GENRE".to_string(),
            separator: ";".to_string(),
        },
        QuickActionChoice::TrimWhitespace => BatchAction::TrimWhitespace {
            target: FieldTarget::AllTextFields,
            collapse_inner: true,
        },
    }
}

pub(super) fn show_action_groups_tab(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    should_apply_groups: &mut Vec<ActionGroup>,
) {
    let groups_len = app.settings.action_groups.len();
    if app.dialogs.batch.selected_group_idx >= groups_len && groups_len > 0 {
        app.dialogs.batch.selected_group_idx = groups_len - 1;
    }

    ui.columns(2, |cols| {
        cols[0].strong(s.grp_saved_chains);
        egui::ScrollArea::vertical()
            .id_salt("action_groups_list")
            .max_height(210.0)
            .show(&mut cols[0], |ui| {
                for (idx, grp) in app.settings.action_groups.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut grp.enabled, "");
                        if ui
                            .selectable_label(app.dialogs.batch.selected_group_idx == idx, &grp.name)
                            .clicked()
                        {
                            app.dialogs.batch.selected_group_idx = idx;
                        }
                    });
                }
            });

        cols[0].horizontal_wrapped(|ui| {
            if ui
                .add_enabled(groups_len > 0, egui::Button::new(s.grp_run))
                .clicked()
            {
                should_apply_groups
                    .push(app.settings.action_groups[app.dialogs.batch.selected_group_idx].clone());
            }
            let checked_count = app.settings.action_groups.iter().filter(|g| g.enabled).count();
            if ui
                .add_enabled(
                    checked_count > 0,
                    egui::Button::new(format!("Run Checked ({checked_count})")),
                )
                .clicked()
            {
                for g in &app.settings.action_groups {
                    if g.enabled {
                        should_apply_groups.push(g.clone());
                    }
                }
            }
            if ui.small_button("New +").clicked() {
                app.dialogs.batch.editing_group_idx = None;
                app.dialogs.batch.editing_step_idx = None;
                app.dialogs.batch.editing_step_draft = None;
                app.dialogs.batch.draft_group_name = "New Action Group".to_string();
                app.dialogs.batch.draft_group_actions.clear();
                app.dialogs.batch.draft_disabled_steps.clear();
            }
            if ui
                .add_enabled(groups_len > 0, egui::Button::new("Edit"))
                .clicked()
            {
                let g = &app.settings.action_groups[app.dialogs.batch.selected_group_idx];
                app.dialogs.batch.draft_group_name = g.name.clone();
                app.dialogs.batch.draft_group_actions = g.actions.clone();
                app.dialogs.batch.draft_disabled_steps = g.disabled_steps.clone();
                app.dialogs.batch.editing_group_idx = Some(app.dialogs.batch.selected_group_idx);
            }
            if ui
                .add_enabled(groups_len > 0, egui::Button::new("Duplicate"))
                .clicked()
            {
                let mut copy = app.settings.action_groups[app.dialogs.batch.selected_group_idx].clone();
                copy.name = format!("{} (Copy)", copy.name);
                sync_action_group_mta(&default_actions_dir(), &copy);
                app.settings.action_groups.push(copy);
                app.dialogs.batch.selected_group_idx = app.settings.action_groups.len() - 1;
            }
            if small_icon_button(
                ui,
                IconKind::ArrowUp,
                groups_len > 1 && app.dialogs.batch.selected_group_idx > 0,
            )
            .on_hover_text("Move group up")
            .clicked()
            {
                let idx = app.dialogs.batch.selected_group_idx;
                app.settings.action_groups.swap(idx, idx - 1);
                app.dialogs.batch.selected_group_idx = idx - 1;
            }
            if small_icon_button(
                ui,
                IconKind::ArrowDown,
                groups_len > 1 && app.dialogs.batch.selected_group_idx + 1 < groups_len,
            )
            .on_hover_text("Move group down")
            .clicked()
            {
                let idx = app.dialogs.batch.selected_group_idx;
                app.settings.action_groups.swap(idx, idx + 1);
                app.dialogs.batch.selected_group_idx = idx + 1;
            }
            ui.menu_button("Utils", |ui| {
                if ui.button("Check all").clicked() {
                    for g in &mut app.settings.action_groups {
                        g.enabled = true;
                    }
                    ui.close();
                }
                if ui.button("Uncheck all").clicked() {
                    for g in &mut app.settings.action_groups {
                        g.enabled = false;
                    }
                    ui.close();
                }
                if ui.button("Invert selection").clicked() {
                    for g in &mut app.settings.action_groups {
                        g.enabled = !g.enabled;
                    }
                    ui.close();
                }
                ui.separator();
                if ui.button(s.grp_defaults).clicked() {
                    app.settings.action_groups = default_action_groups();
                    app.dialogs.batch.selected_group_idx = 0;
                    app.dialogs.batch.editing_group_idx = None;
                    ui.close();
                }
            });
            if ui
                .add_enabled(groups_len > 1, egui::Button::new(s.grp_delete))
                .clicked()
            {
                let removed = app
                    .settings
                    .action_groups
                    .remove(app.dialogs.batch.selected_group_idx);
                delete_action_group_mta(&default_actions_dir(), &removed.name);
                if app.dialogs.batch.editing_group_idx == Some(app.dialogs.batch.selected_group_idx) {
                    app.dialogs.batch.editing_group_idx = None;
                    app.dialogs.batch.editing_step_idx = None;
                    app.dialogs.batch.editing_step_draft = None;
                }
                if app.dialogs.batch.selected_group_idx >= app.settings.action_groups.len() {
                    app.dialogs.batch.selected_group_idx =
                        app.settings.action_groups.len().saturating_sub(1);
                }
            }
            if ui.small_button("Preview Group").clicked() {
                app.dialogs.batch.group_preview_open = !app.dialogs.batch.group_preview_open;
            }
            if ui.small_button("Export .mta / .json").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_file_name("krate_actions.mta")
                    .add_filter("Mp3tag Action Group (.mta)", &["mta"])
                    .add_filter("Krate Actions JSON", &["json"])
                    .save_file()
            {
                let is_mta = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("mta"));
                if is_mta {
                    if let Some(grp) = app
                        .settings
                        .action_groups
                        .get(app.dialogs.batch.selected_group_idx)
                    {
                        let _ = std::fs::write(path, format_mta_ini(grp));
                    }
                } else if let Ok(json) = serde_json::to_string_pretty(&app.settings.action_groups) {
                    let _ = std::fs::write(path, json);
                }
            }
            if ui.small_button("Import .mta / .json").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Actions (.mta / .json)", &["mta", "json"])
                    .pick_file()
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                if let Ok(imported) = serde_json::from_str::<Vec<ActionGroup>>(&text) {
                    app.settings.action_groups.extend(imported);
                } else {
                    let name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Imported MTA");
                    match parse_mta_ini(name, &text) {
                        Ok(grp) => {
                            app.settings.action_groups.push(grp);
                            app.dialogs.batch.error = None;
                        }
                        Err(e) => {
                            app.dialogs.batch.error = Some(e);
                        }
                    }
                }
            }
        });

        cols[1].strong(s.grp_steps_builder);
        if let Some(grp) = app
            .settings
            .action_groups
            .get(app.dialogs.batch.selected_group_idx)
        {
            cols[1].label(egui::RichText::new(s.grp_selected_steps).small());
            for (i, act) in grp.actions.iter().enumerate() {
                cols[1].label(format!("{}. {}", i + 1, s.describe_action(act)));
            }
        }
        cols[1].separator();
        cols[1].horizontal(|ui| {
            ui.label(egui::RichText::new(s.grp_draft_steps).small());
            ui.menu_button("+ Add action", |ui| {
                for choice in QuickActionChoice::ALL {
                    if ui.button(choice.label()).clicked() {
                        let new_act = default_action_for_choice(choice);
                        app.dialogs.batch.draft_group_actions.push(new_act.clone());
                        let new_idx = app.dialogs.batch.draft_group_actions.len() - 1;
                        app.dialogs.batch.editing_step_idx = Some(new_idx);
                        app.dialogs.batch.editing_step_draft = Some(new_act);
                        ui.close();
                    }
                }
            });
        });
        let mut remove_draft_idx: Option<usize> = None;
        let mut dup_draft_idx: Option<usize> = None;
        let mut swap_draft: Option<(usize, usize)> = None;
        let mut start_edit_step: Option<usize> = None;
        let draft_len = app.dialogs.batch.draft_group_actions.len();
        for (i, act) in app.dialogs.batch.draft_group_actions.iter().enumerate() {
            let mut step_enabled = !app.dialogs.batch.draft_disabled_steps.contains(&i);
            cols[1].horizontal(|ui| {
                if ui.checkbox(&mut step_enabled, "").changed() {
                    if step_enabled {
                        app.dialogs.batch.draft_disabled_steps.retain(|&x| x != i);
                    } else if !app.dialogs.batch.draft_disabled_steps.contains(&i) {
                        app.dialogs.batch.draft_disabled_steps.push(i);
                    }
                }
                let lbl_text = format!("{}. {}", i + 1, s.describe_action(act));
                if step_enabled {
                    ui.label(lbl_text);
                } else {
                    ui.label(
                        egui::RichText::new(lbl_text)
                            .strikethrough()
                            .color(ui.visuals().weak_text_color()),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_icon_button(ui, IconKind::Clear, true).clicked() {
                        remove_draft_idx = Some(i);
                    }
                    if ui.small_button("Dup").on_hover_text("Duplicate step").clicked() {
                        dup_draft_idx = Some(i);
                    }
                    if ui.small_button("Edit").clicked() {
                        start_edit_step = Some(i);
                    }
                    if small_icon_button(ui, IconKind::ArrowDown, i + 1 < draft_len).clicked() {
                        swap_draft = Some((i, i + 1));
                    }
                    if small_icon_button(ui, IconKind::ArrowUp, i > 0).clicked() {
                        swap_draft = Some((i, i - 1));
                    }
                });
            });
        }
        if let Some(idx) = dup_draft_idx
            && let Some(act) = app.dialogs.batch.draft_group_actions.get(idx).cloned()
        {
            app.dialogs.batch.draft_group_actions.insert(idx + 1, act);
        }
        if let Some(idx) = start_edit_step
            && let Some(act) = app.dialogs.batch.draft_group_actions.get(idx).cloned()
        {
            app.dialogs.batch.editing_step_idx = Some(idx);
            app.dialogs.batch.editing_step_draft = Some(act);
        }
        if let Some((a, b)) = swap_draft {
            app.dialogs.batch.draft_group_actions.swap(a, b);
            app.dialogs.batch.editing_step_idx = None;
            app.dialogs.batch.editing_step_draft = None;
        }
        if let Some(idx) = remove_draft_idx {
            app.dialogs.batch.draft_group_actions.remove(idx);
            app.dialogs.batch.draft_disabled_steps.retain(|&x| x != idx);
            for d in &mut app.dialogs.batch.draft_disabled_steps {
                if *d > idx {
                    *d -= 1;
                }
            }
            if app.dialogs.batch.editing_step_idx == Some(idx) {
                app.dialogs.batch.editing_step_idx = None;
                app.dialogs.batch.editing_step_draft = None;
            }
        }

        if let (Some(step_idx), Some(step_draft)) = (
            app.dialogs.batch.editing_step_idx,
            app.dialogs.batch.editing_step_draft.as_mut(),
        ) {
            let mut commit_step = false;
            let mut cancel_step = false;
            egui::Frame::group(cols[1].style()).show(&mut cols[1], |ui| {
                ui.strong(format!("Edit Step #{}", step_idx + 1));
                render_batch_action_editor(
                    ui,
                    s,
                    "inline_step",
                    step_draft,
                    &mut app.dialogs.batch.editing_step_custom_target,
                    &app.dialogs.export_templates,
                    Some(PatternFieldCtx {
                        history: &app.settings.pattern_history,
                        favorites: &mut app.settings.favorite_patterns,
                    }),
                );
                ui.horizontal(|ui| {
                    if ui.small_button("Update Step").clicked() {
                        commit_step = true;
                    }
                    if ui.small_button("Cancel").clicked() {
                        cancel_step = true;
                    }
                });
            });
            if commit_step {
                if let Some(updated) = app.dialogs.batch.editing_step_draft.take()
                    && step_idx < app.dialogs.batch.draft_group_actions.len()
                {
                    app.dialogs.batch.draft_group_actions[step_idx] = updated;
                }
                app.dialogs.batch.editing_step_idx = None;
            } else if cancel_step {
                app.dialogs.batch.editing_step_idx = None;
                app.dialogs.batch.editing_step_draft = None;
            }
        }

        cols[1].horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.batch.draft_group_name)
                    .desired_width(160.0)
                    .hint_text(s.grp_new_name_hint),
            );
            let can_save = !app.dialogs.batch.draft_group_name.trim().is_empty()
                && !app.dialogs.batch.draft_group_actions.is_empty();
            let btn_lbl = if app.dialogs.batch.editing_group_idx.is_some() {
                "Update Group"
            } else {
                s.grp_save_btn
            };
            if ui.add_enabled(can_save, egui::Button::new(btn_lbl)).clicked() {
                let grp = ActionGroup {
                    name: app.dialogs.batch.draft_group_name.trim().to_string(),
                    actions: std::mem::take(&mut app.dialogs.batch.draft_group_actions),
                    enabled: true,
                    disabled_steps: std::mem::take(&mut app.dialogs.batch.draft_disabled_steps),
                };
                sync_action_group_mta(&default_actions_dir(), &grp);
                app.dialogs.batch.draft_group_name.clear();
                app.dialogs.batch.editing_step_idx = None;
                app.dialogs.batch.editing_step_draft = None;
                if let Some(edit_idx) = app.dialogs.batch.editing_group_idx.take()
                    && edit_idx < app.settings.action_groups.len()
                {
                    let old_name = app.settings.action_groups[edit_idx].name.clone();
                    if !old_name.eq_ignore_ascii_case(&grp.name) {
                        delete_action_group_mta(&default_actions_dir(), &old_name);
                    }
                    app.settings.action_groups[edit_idx] = grp;
                    app.dialogs.batch.selected_group_idx = edit_idx;
                } else {
                    app.settings.action_groups.push(grp);
                    app.dialogs.batch.selected_group_idx = app.settings.action_groups.len() - 1;
                }
            }
            if app.dialogs.batch.editing_group_idx.is_some() && ui.small_button("Cancel").clicked() {
                app.dialogs.batch.editing_group_idx = None;
                app.dialogs.batch.editing_step_idx = None;
                app.dialogs.batch.editing_step_draft = None;
                app.dialogs.batch.draft_group_name.clear();
                app.dialogs.batch.draft_group_actions.clear();
            }
        });
    });

    if app.dialogs.batch.group_preview_open
        && let Some(grp) = app
            .settings
            .action_groups
            .get(app.dialogs.batch.selected_group_idx)
    {
        ui.separator();
        let targets = app.target_tracks_for_tool();
        match preview_action_group(&targets, grp) {
            Ok(changes) => {
                ui.label(format!(
                    "Group '{}' preview ({} net field changes):",
                    grp.name,
                    changes.len()
                ));
                egui::ScrollArea::vertical()
                    .id_salt("group_preview_scroll")
                    .max_height(140.0)
                    .show(ui, |ui| {
                        egui::Grid::new("group_preview_grid")
                            .striped(true)
                            .num_columns(4)
                            .show(ui, |ui| {
                                ui.strong(s.col_file);
                                ui.strong(s.col_field);
                                ui.strong(s.col_old);
                                ui.strong(s.col_new);
                                ui.end_row();
                                for ch in changes.iter().take(100) {
                                    ui.label(&ch.file_name);
                                    ui.label(&ch.field_name);
                                    ui.label(&ch.old_value);
                                    ui.label(
                                        egui::RichText::new(&ch.new_value)
                                            .color(egui::Color32::from_rgb(100, 200, 130)),
                                    );
                                    ui.end_row();
                                }
                            });
                    });
            }
            Err(err) => {
                ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
            }
        }
    }

    if let Some(err) = &app.dialogs.batch.error {
        ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
    }
}

