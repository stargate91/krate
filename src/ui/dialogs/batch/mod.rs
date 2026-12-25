mod action_editor;
mod cover_tab;
mod groups_tab;
mod registry;

use std::collections::HashSet;

use eframe::egui;

use crate::core::actions::{
    ActionGroup, BatchAction, CaseMode, CoverBatchAction, CoverExportOverwrite, FieldTarget,
    apply_batch_action, collect_directory_renames, collect_filename_renames, preview_batch_action,
};
use crate::core::cover_ops::CoverTargetFormat;
use crate::core::export::PlaylistFormat;
use crate::core::i18n::Strings;
use crate::core::model::{CoverKind, FieldKey};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use action_editor::{PatternFieldCtx, render_batch_action_editor};
use cover_tab::show_cover_actions_tab;
use groups_tab::show_action_groups_tab;
use registry::QuickActionChoice;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchTab {
    Case,
    Trim,
    SimpleReplace,
    Regex,
    Format,
    Guess,
    Codepage,
    ImportText,
    Cleanup,
    CoverActions,
    ExportPlaylist,
    Groups,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupOp {
    SplitField,
    MergeDuplicate,
    RemoveDuplicate,
    RemoveFields,
    RemoveFieldsExcept,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverBatchOp {
    ImportFromFile,
    ExportToFile,
    AdjustCover,
    SetProperties,
}

pub struct BatchDialogState {
    pub tab: BatchTab,
    pub custom_target: String,
    pub case: BatchAction,
    pub trim: BatchAction,
    pub replace: BatchAction,
    pub regex: BatchAction,
    pub format: BatchAction,
    pub guess: BatchAction,
    pub codepage: BatchAction,
    pub import_text: BatchAction,
    pub cleanup: BatchAction,
    pub export_is_playlist: bool,
    pub playlist_step: BatchAction,
    pub export_step: BatchAction,
    pub cover: CoverBatchAction,
    pub error: Option<String>,
    pub selected_group_idx: usize,
    pub editing_group_idx: Option<usize>,
    pub editing_step_idx: Option<usize>,
    pub editing_step_draft: Option<BatchAction>,
    pub editing_step_custom_target: String,
    pub group_preview_open: bool,
    pub draft_group_name: String,
    pub draft_group_actions: Vec<BatchAction>,
    pub draft_disabled_steps: Vec<usize>,
}

impl Default for BatchDialogState {
    fn default() -> Self {
        Self {
            tab: BatchTab::Case,
            custom_target: String::new(),
            case: BatchAction::ChangeCaseCustom {
                target: FieldTarget::AllTextFields,
                mode: CaseMode::TitleCase,
                word_delimiters: String::new(),
                preserve_uppercase: false,
                sentence_first_only: false,
            },
            trim: BatchAction::TrimWhitespace {
                target: FieldTarget::AllTextFields,
                collapse_inner: true,
            },
            replace: BatchAction::SimpleReplace {
                target: FieldTarget::AllTextFields,
                find: String::new(),
                replace: String::new(),
                case_sensitive: false,
                whole_words: false,
            },
            regex: BatchAction::RegexReplace {
                target: FieldTarget::AllTextFields,
                pattern: String::new(),
                replacement: String::new(),
                case_insensitive: true,
                whole_words: false,
            },
            format: BatchAction::FormatAnyField {
                field_name: "ALBUMARTIST".to_string(),
                template: "%artist%".to_string(),
                pad_track: true,
            },
            guess: BatchAction::GuessValues {
                source_template: "%title%".to_string(),
                target_pattern: "%artist% - %title%".to_string(),
            },
            codepage: BatchAction::ConvertCodepage {
                target: FieldTarget::AllTextFields,
                codepage: "windows-1250".to_string(),
            },
            import_text: BatchAction::ImportTextFile {
                target_field: "UNSYNCEDLYRICS".to_string(),
                file_pattern: "%artist% - %title%.txt".to_string(),
            },
            cleanup: BatchAction::SplitFieldBySeparator {
                field_name: "GENRE".to_string(),
                separator: "; ".to_string(),
            },
            export_is_playlist: true,
            playlist_step: BatchAction::GeneratePlaylistStep {
                template_path: "%album%.m3u8".to_string(),
                format: PlaylistFormat::M3u8,
                relative_paths: true,
                title_template: "%artist% - %title%".to_string(),
                sort_pattern: String::new(),
                no_create_dirs: false,
            },
            export_step: BatchAction::ExportStep {
                script: "%track%\t%artist%\t%title%\n".to_string(),
                output_path_pattern: "%_folderpath%export.txt".to_string(),
                append: false,
                one_file_per_dir: false,
            },
            cover: CoverBatchAction::ImportFromFile {
                pattern: "folder.jpg".to_string(),
                pic_type: CoverKind::Front,
                delete_existing: false,
            },
            error: None,
            selected_group_idx: 0,
            editing_group_idx: None,
            editing_step_idx: None,
            editing_step_draft: None,
            editing_step_custom_target: String::new(),
            group_preview_open: false,
            draft_group_name: String::new(),
            draft_group_actions: Vec::new(),
            draft_disabled_steps: Vec::new(),
        }
    }
}

impl BatchDialogState {
    pub fn cleanup_op(&self) -> CleanupOp {
        match &self.cleanup {
            BatchAction::SplitFieldBySeparator { .. } => CleanupOp::SplitField,
            BatchAction::MergeDuplicateFields { .. } => CleanupOp::MergeDuplicate,
            BatchAction::RemoveDuplicateFields { .. } => CleanupOp::RemoveDuplicate,
            BatchAction::RemoveFields { .. } => CleanupOp::RemoveFields,
            BatchAction::RemoveFieldsExcept { .. } => CleanupOp::RemoveFieldsExcept,
            _ => CleanupOp::SplitField,
        }
    }

    pub fn set_cleanup_op(&mut self, op: CleanupOp) {
        if self.cleanup_op() == op {
            return;
        }
        let field = match &self.cleanup {
            BatchAction::SplitFieldBySeparator { field_name, .. }
            | BatchAction::MergeDuplicateFields { field_name, .. } => field_name.clone(),
            BatchAction::RemoveDuplicateFields { field_name } => {
                field_name.clone().unwrap_or_else(|| "GENRE".to_string())
            }
            _ => "GENRE".to_string(),
        };
        self.cleanup = match op {
            CleanupOp::SplitField => BatchAction::SplitFieldBySeparator {
                field_name: field,
                separator: "; ".to_string(),
            },
            CleanupOp::MergeDuplicate => BatchAction::MergeDuplicateFields {
                field_name: field,
                separator: "; ".to_string(),
                remove_duplicates: false,
            },
            CleanupOp::RemoveDuplicate => BatchAction::RemoveDuplicateFields {
                field_name: (!field.trim().is_empty()).then_some(field),
            },
            CleanupOp::RemoveFields => BatchAction::RemoveFields {
                fields: vec!["COMMENT".to_string(), "ENCODER".to_string()],
            },
            CleanupOp::RemoveFieldsExcept => BatchAction::RemoveFieldsExcept {
                keep_fields: vec!["TITLE".to_string(), "ARTIST".to_string(), "ALBUM".to_string()],
            },
        };
    }

    pub fn cover_op(&self) -> CoverBatchOp {
        match &self.cover {
            CoverBatchAction::ImportFromFile { .. } => CoverBatchOp::ImportFromFile,
            CoverBatchAction::ExportToFile { .. } => CoverBatchOp::ExportToFile,
            CoverBatchAction::AdjustCover { .. } => CoverBatchOp::AdjustCover,
            CoverBatchAction::SetCoverProperties { .. } => CoverBatchOp::SetProperties,
        }
    }

    pub fn set_cover_op(&mut self, op: CoverBatchOp) {
        if self.cover_op() == op {
            return;
        }
        self.cover = match op {
            CoverBatchOp::ImportFromFile => CoverBatchAction::ImportFromFile {
                pattern: "folder.jpg".to_string(),
                pic_type: CoverKind::Front,
                delete_existing: false,
            },
            CoverBatchOp::ExportToFile => CoverBatchAction::ExportToFile {
                pattern: "folder.jpg".to_string(),
                filter_kind: None,
                export_all: false,
                overwrite_mode: CoverExportOverwrite::Rename,
                skip_duplicates: false,
            },
            CoverBatchOp::AdjustCover => CoverBatchAction::AdjustCover {
                max_dim: Some(1000),
                target_format: CoverTargetFormat::Jpeg,
                quality: 90,
                max_size_kb: None,
                filter_kind: None,
            },
            CoverBatchOp::SetProperties => CoverBatchAction::SetCoverProperties {
                pic_type: CoverKind::Front,
                description: None,
                update_type: true,
                filter_kind: None,
            },
        };
    }

    pub fn current_batch_action(&self) -> BatchAction {
        match self.tab {
            BatchTab::Case => match &self.case {
                BatchAction::ChangeCaseCustom {
                    target,
                    mode,
                    word_delimiters,
                    preserve_uppercase,
                    sentence_first_only,
                } if word_delimiters.trim().is_empty()
                    && !*preserve_uppercase
                    && !*sentence_first_only =>
                {
                    BatchAction::ChangeCase {
                        target: target.clone(),
                        mode: *mode,
                    }
                }
                other => other.clone(),
            },
            BatchTab::Trim => self.trim.clone(),
            BatchTab::SimpleReplace => self.replace.clone(),
            BatchTab::Regex => self.regex.clone(),
            BatchTab::Guess => self.guess.clone(),
            BatchTab::Codepage => self.codepage.clone(),
            BatchTab::ImportText => self.import_text.clone(),
            BatchTab::Cleanup => self.cleanup.clone(),
            BatchTab::ExportPlaylist => {
                if self.export_is_playlist {
                    self.playlist_step.clone()
                } else {
                    self.export_step.clone()
                }
            }
            BatchTab::Format | BatchTab::CoverActions | BatchTab::Groups => match &self.format {
                BatchAction::FormatAnyField {
                    field_name,
                    template,
                    pad_track,
                } => {
                    let fnm = field_name.trim().to_ascii_uppercase();
                    if let Some(fk) = FieldKey::from_name(&fnm) {
                        BatchAction::FormatField {
                            target: fk,
                            template: template.clone(),
                            pad_track: *pad_track,
                        }
                    } else {
                        BatchAction::FormatAnyField {
                            field_name: fnm,
                            template: template.clone(),
                            pad_track: *pad_track,
                        }
                    }
                }
                other => other.clone(),
            },
        }
    }

    pub fn current_cover_action(&self) -> CoverBatchAction {
        self.cover.clone()
    }
}

pub fn show_quick_action(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_single = false;

    if app.dialogs.batch.tab == BatchTab::Groups {
        app.dialogs.batch.tab = BatchTab::Case;
    }
    let mut choice = QuickActionChoice::from_state(&app.dialogs.batch);

    egui::Window::new("Quick Action")
        .open(&mut open)
        .default_width(680.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("Action type:");
                egui::ComboBox::from_id_salt("quick_action_type_combo")
                    .width(260.0)
                    .selected_text(choice.label())
                    .show_ui(ui, |ui| {
                        for opt in QuickActionChoice::ALL {
                            if ui.selectable_value(&mut choice, opt, opt.label()).clicked() {
                                opt.apply_to_state(&mut app.dialogs.batch);
                            }
                        }
                    });
            });
            ui.separator();

            if app.dialogs.batch.tab == BatchTab::CoverActions {
                show_cover_actions_tab(app, s, ui);
                return;
            }
            render_single_action_tab_body(app, s, ui);
            render_single_action_preview_and_run(app, s, ui, &mut should_apply_single, false);
        });

    if should_apply_single {
        execute_single_batch_action(app, s);
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

pub fn show_batch_actions(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_single = false;
    let mut should_apply_groups: Vec<ActionGroup> = Vec::new();

    egui::Window::new(s.dlg_batch_title)
        .open(&mut open)
        .default_width(740.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Case, s.tab_case);
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Trim, s.tab_trim);
                ui.selectable_value(
                    &mut app.dialogs.batch.tab,
                    BatchTab::SimpleReplace,
                    s.tab_replace,
                );
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Regex, s.tab_regex);
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Format, s.tab_format);
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Guess, s.tab_guess);
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Codepage, "Codepage");
                ui.selectable_value(
                    &mut app.dialogs.batch.tab,
                    BatchTab::ImportText,
                    "Import Text",
                );
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Cleanup, s.tab_cleanup);
                ui.selectable_value(
                    &mut app.dialogs.batch.tab,
                    BatchTab::CoverActions,
                    s.tab_cover_actions,
                );
                ui.selectable_value(
                    &mut app.dialogs.batch.tab,
                    BatchTab::ExportPlaylist,
                    "Export / Playlist",
                );
                ui.selectable_value(&mut app.dialogs.batch.tab, BatchTab::Groups, s.tab_groups);
            });
            ui.separator();

            if app.dialogs.batch.tab == BatchTab::Groups {
                show_action_groups_tab(app, s, ui, &mut should_apply_groups);
                return;
            }
            if app.dialogs.batch.tab == BatchTab::CoverActions {
                show_cover_actions_tab(app, s, ui);
                return;
            }

            render_single_action_tab_body(app, s, ui);
            render_single_action_preview_and_run(app, s, ui, &mut should_apply_single, true);
        });

    if should_apply_single {
        execute_single_batch_action(app, s);
    } else if !should_apply_groups.is_empty() {
        match app.execute_action_groups(&should_apply_groups) {
            Ok(total_count) => {
                app.status_message =
                    format!("Action Group(s): {total_count} field change(s) applied.");
                app.dialogs.active = ActiveDialog::None;
            }
            Err(err) => {
                app.dialogs.batch.error = Some(err);
            }
        }
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn render_single_action_tab_body(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    let tab = app.dialogs.batch.tab;
    if tab == BatchTab::Cleanup {
        let mut op = app.dialogs.batch.cleanup_op();
        let op_label = match op {
            CleanupOp::SplitField => "Split field by separator",
            CleanupOp::MergeDuplicate => "Merge duplicate fields",
            CleanupOp::RemoveDuplicate => "Remove duplicate fields",
            CleanupOp::RemoveFields => "Remove fields",
            CleanupOp::RemoveFieldsExcept => "Remove fields except",
        };
        ui.horizontal(|ui| {
            ui.label(s.lbl_cleanup_op);
            egui::ComboBox::from_id_salt("cleanup_op_combo")
                .selected_text(op_label)
                .show_ui(ui, |ui| {
                    for (variant, lbl) in [
                        (CleanupOp::SplitField, "Split field by separator"),
                        (CleanupOp::MergeDuplicate, "Merge duplicate fields"),
                        (CleanupOp::RemoveDuplicate, "Remove duplicate fields"),
                        (CleanupOp::RemoveFields, "Remove fields"),
                        (CleanupOp::RemoveFieldsExcept, "Remove fields except"),
                    ] {
                        if ui.selectable_value(&mut op, variant, lbl).clicked() {
                            app.dialogs.batch.set_cleanup_op(variant);
                        }
                    }
                });
        });
    } else if tab == BatchTab::ExportPlaylist {
        ui.horizontal(|ui| {
            ui.radio_value(
                &mut app.dialogs.batch.export_is_playlist,
                true,
                "Generate Playlists",
            );
            ui.radio_value(
                &mut app.dialogs.batch.export_is_playlist,
                false,
                "Export Metadata Step",
            );
        });
    }

    let export_templates = &app.dialogs.export_templates;
    let b = &mut app.dialogs.batch;
    let custom_buf = &mut b.custom_target;
    let act: &mut BatchAction = match tab {
        BatchTab::Case => &mut b.case,
        BatchTab::Trim => &mut b.trim,
        BatchTab::SimpleReplace => &mut b.replace,
        BatchTab::Regex => &mut b.regex,
        BatchTab::Format => &mut b.format,
        BatchTab::Guess => &mut b.guess,
        BatchTab::Codepage => &mut b.codepage,
        BatchTab::ImportText => &mut b.import_text,
        BatchTab::Cleanup => &mut b.cleanup,
        BatchTab::ExportPlaylist => {
            if b.export_is_playlist {
                &mut b.playlist_step
            } else {
                &mut b.export_step
            }
        }
        BatchTab::CoverActions | BatchTab::Groups => unreachable!(),
    };

    render_batch_action_editor(
        ui,
        s,
        "single",
        act,
        custom_buf,
        export_templates,
        Some(PatternFieldCtx {
            history: &app.settings.pattern_history,
            favorites: &mut app.settings.favorite_patterns,
        }),
    );

    if tab == BatchTab::Format {
        ui.horizontal_wrapped(|ui| {
            ui.label(s.lbl_examples);
            if ui.small_button("%artist% -> Album Artist").clicked() {
                app.dialogs.batch.format = BatchAction::FormatAnyField {
                    field_name: "ALBUMARTIST".to_string(),
                    template: "%artist%".to_string(),
                    pad_track: true,
                };
            }
            if ui
                .small_button("$if(%albumartist%,%albumartist%,%artist%)")
                .clicked()
            {
                app.dialogs.batch.format = BatchAction::FormatAnyField {
                    field_name: "ALBUMARTIST".to_string(),
                    template: "$if(%albumartist%,%albumartist%,%artist%)".to_string(),
                    pad_track: true,
                };
            }
        });
    } else if tab == BatchTab::Cleanup {
        ui.add_space(4.0);
        if ui.button(s.btn_strip_all_tags).clicked() {
            app.strip_all_tags_selected();
        }
    }
}

fn render_single_action_preview_and_run(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    should_apply_single: &mut bool,
    allow_add_to_chain: bool,
) {
    ui.separator();
    let action = app.dialogs.batch.current_batch_action();
    let (has_targets, preview_res) = {
        let targets = app.target_tracks_for_tool();
        (!targets.is_empty(), preview_batch_action(&targets, &action))
    };
    match preview_res {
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
            ui.separator();
            ui.horizontal(|ui| {
                let is_export_step = matches!(
                    action,
                    BatchAction::GeneratePlaylistStep { .. } | BatchAction::ExportStep { .. }
                );
                let can_run = !changes.is_empty() || (is_export_step && has_targets);
                let btn_text = if is_export_step {
                    s.btn_apply.to_string()
                } else {
                    format!("{} ({})", s.btn_apply, changes.len())
                };
                if ui.add_enabled(can_run, egui::Button::new(btn_text)).clicked() {
                    *should_apply_single = true;
                }
                if allow_add_to_chain
                    && ui
                        .button(s.btn_add_to_chain)
                        .on_hover_text(s.tip_add_to_chain)
                        .clicked()
                {
                    app.dialogs.batch.draft_group_actions.push(action.clone());
                    app.dialogs.batch.tab = BatchTab::Groups;
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        }
        Err(err) => {
            ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
        }
    }
}

fn execute_single_batch_action(app: &mut KrateApp, s: &Strings) {
    let action = app.dialogs.batch.current_batch_action();
    let target_ids: Vec<u64> = app.target_tracks_for_tool().iter().map(|t| t.id).collect();
    let id_set: HashSet<u64> = target_ids.iter().copied().collect();
    let rename_jobs = {
        let refs = app.target_tracks_for_tool();
        collect_filename_renames(&refs, &action).unwrap_or_default()
    };
    let dir_jobs = {
        let refs = app.target_tracks_for_tool();
        collect_directory_renames(&refs, &action).unwrap_or_default()
    };
    let before = app.capture_snapshots(&target_ids);
    match apply_batch_action(&mut app.tracks, &id_set, &action) {
        Ok(count) => {
            if count > 0 {
                app.push_tag_history(s.hist_batch, before, None);
            }
            if !rename_jobs.is_empty() {
                app.worker_status.renaming = true;
                app.worker.send(WorkerCommand::RenameTracks {
                    jobs: rename_jobs,
                    prune_empty_dirs: app.settings.prune_empty_dirs_on_move,
                    move_companion_files: app.settings.move_companion_files_on_rename,
                });
            }
            if !dir_jobs.is_empty() {
                app.worker_status.renaming = true;
                app.worker.send(WorkerCommand::RenameDirectories { jobs: dir_jobs });
            }
            app.editor_sync_needed = true;
            app.view_dirty = true;
            app.sort_needed = true;
            app.status_message =
                format!("Batch Action: {count} field(s) updated (Ctrl+S to save).");
            app.maybe_auto_save();
            app.dialogs.active = ActiveDialog::None;
        }
        Err(err) => {
            app.dialogs.batch.error = Some(err);
        }
    }
}
