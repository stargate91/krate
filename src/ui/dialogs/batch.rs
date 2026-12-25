use std::collections::HashSet;

use eframe::egui;

use crate::core::actions::{
    ActionGroup, BatchAction, CaseMode, CoverBatchAction, CoverExportOverwrite, FieldTarget,
    SUPPORTED_CODEPAGES, apply_batch_action, collect_directory_renames, collect_filename_renames,
    default_action_groups, default_actions_dir, delete_action_group_mta, format_mta_ini,
    parse_mta_ini, preview_action_group, preview_batch_action, sync_action_group_mta,
};
use crate::core::export::{PlaylistFormat, strip_filename_directive};
use crate::core::i18n::Strings;
use crate::core::io::CoverTargetFormat;
use crate::core::model::{CoverKind, FieldKey};
use crate::ui::dialogs::format_string_field;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, BatchTab, CleanupOp, CoverBatchOp, DialogState, KrateApp};
use crate::worker::WorkerCommand;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuickActionChoice {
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
    const ALL: [Self; 19] = [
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

    fn label(self) -> &'static str {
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

    fn from_state(d: &DialogState) -> Self {
        match d.batch_tab {
            BatchTab::Case | BatchTab::Groups => Self::CaseConversion,
            BatchTab::Trim => Self::TrimWhitespace,
            BatchTab::SimpleReplace => Self::Replace,
            BatchTab::Regex => Self::ReplaceWithRegex,
            BatchTab::Format => Self::FormatValue,
            BatchTab::Guess => Self::GuessValues,
            BatchTab::Codepage => Self::ConvertCodepage,
            BatchTab::ImportText => Self::ImportTextFile,
            BatchTab::Cleanup => match d.batch_cleanup_op {
                CleanupOp::SplitField => Self::SplitFieldBySeparator,
                CleanupOp::MergeDuplicate => Self::MergeDuplicateFields,
                CleanupOp::RemoveDuplicate => Self::RemoveDuplicateFields,
                CleanupOp::RemoveFields => Self::RemoveFields,
                CleanupOp::RemoveFieldsExcept => Self::RemoveFieldsExcept,
            },
            BatchTab::CoverActions => match d.cover_batch_op {
                CoverBatchOp::ImportFromFile => Self::ImportCoverFromFile,
                CoverBatchOp::ExportToFile => Self::ExportCoverToFile,
                CoverBatchOp::AdjustCover => Self::AdjustCover,
                CoverBatchOp::SetProperties => Self::SetCoverProperties,
            },
            BatchTab::ExportPlaylist => {
                if d.batch_export_is_playlist {
                    Self::GeneratePlaylists
                } else {
                    Self::Export
                }
            }
        }
    }

    fn apply_to_state(self, d: &mut DialogState) {
        match self {
            Self::AdjustCover => {
                d.batch_tab = BatchTab::CoverActions;
                d.cover_batch_op = CoverBatchOp::AdjustCover;
            }
            Self::CaseConversion => d.batch_tab = BatchTab::Case,
            Self::ConvertCodepage => d.batch_tab = BatchTab::Codepage,
            Self::Export => {
                d.batch_tab = BatchTab::ExportPlaylist;
                d.batch_export_is_playlist = false;
            }
            Self::ExportCoverToFile => {
                d.batch_tab = BatchTab::CoverActions;
                d.cover_batch_op = CoverBatchOp::ExportToFile;
            }
            Self::FormatValue => d.batch_tab = BatchTab::Format,
            Self::GeneratePlaylists => {
                d.batch_tab = BatchTab::ExportPlaylist;
                d.batch_export_is_playlist = true;
            }
            Self::GuessValues => d.batch_tab = BatchTab::Guess,
            Self::ImportCoverFromFile => {
                d.batch_tab = BatchTab::CoverActions;
                d.cover_batch_op = CoverBatchOp::ImportFromFile;
            }
            Self::ImportTextFile => d.batch_tab = BatchTab::ImportText,
            Self::MergeDuplicateFields => {
                d.batch_tab = BatchTab::Cleanup;
                d.batch_cleanup_op = CleanupOp::MergeDuplicate;
            }
            Self::RemoveDuplicateFields => {
                d.batch_tab = BatchTab::Cleanup;
                d.batch_cleanup_op = CleanupOp::RemoveDuplicate;
            }
            Self::RemoveFields => {
                d.batch_tab = BatchTab::Cleanup;
                d.batch_cleanup_op = CleanupOp::RemoveFields;
            }
            Self::RemoveFieldsExcept => {
                d.batch_tab = BatchTab::Cleanup;
                d.batch_cleanup_op = CleanupOp::RemoveFieldsExcept;
            }
            Self::Replace => d.batch_tab = BatchTab::SimpleReplace,
            Self::ReplaceWithRegex => d.batch_tab = BatchTab::Regex,
            Self::SetCoverProperties => {
                d.batch_tab = BatchTab::CoverActions;
                d.cover_batch_op = CoverBatchOp::SetProperties;
            }
            Self::SplitFieldBySeparator => {
                d.batch_tab = BatchTab::Cleanup;
                d.batch_cleanup_op = CleanupOp::SplitField;
            }
            Self::TrimWhitespace => d.batch_tab = BatchTab::Trim,
        }
    }
}

pub fn show_quick_action(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_single = false;

    if app.dialogs.batch_tab == BatchTab::Groups {
        app.dialogs.batch_tab = BatchTab::Case;
    }
    let mut choice = QuickActionChoice::from_state(&app.dialogs);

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
                                opt.apply_to_state(&mut app.dialogs);
                            }
                        }
                    });
            });
            ui.separator();

            if app.dialogs.batch_tab == BatchTab::CoverActions {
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
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Case, s.tab_case);
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Trim, s.tab_trim);
                ui.selectable_value(
                    &mut app.dialogs.batch_tab,
                    BatchTab::SimpleReplace,
                    s.tab_replace,
                );
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Regex, s.tab_regex);
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Format, s.tab_format);
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Guess, s.tab_guess);
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Codepage, "Codepage");
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::ImportText, "Import Text");
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Cleanup, s.tab_cleanup);
                ui.selectable_value(
                    &mut app.dialogs.batch_tab,
                    BatchTab::CoverActions,
                    s.tab_cover_actions,
                );
                ui.selectable_value(
                    &mut app.dialogs.batch_tab,
                    BatchTab::ExportPlaylist,
                    "Export / Playlist",
                );
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Groups, s.tab_groups);
            });
            ui.separator();

            if app.dialogs.batch_tab == BatchTab::Groups {
                show_action_groups_tab(app, s, ui, &mut should_apply_groups);
                return;
            }
            if app.dialogs.batch_tab == BatchTab::CoverActions {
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
                app.status_message = format!(
                    "Action Group(s): {total_count} field change(s) applied."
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

fn render_single_action_tab_body(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
            match app.dialogs.batch_tab {
                BatchTab::Case => {
                    render_target_combo(
                        ui,
                        s,
                        s.lbl_target_field,
                        &mut app.dialogs.batch_target,
                        &mut app.dialogs.batch_custom_target,
                    );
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
                    if app.dialogs.batch_case_mode == CaseMode::TitleCase {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Word delimiters (blank = default):");
                            ui.add(
                                egui::TextEdit::singleline(&mut app.dialogs.batch_case_delimiters)
                                    .desired_width(140.0)
                                    .hint_text("e.g. ([/-."),
                            );
                            ui.checkbox(
                                &mut app.dialogs.batch_case_preserve_upper,
                                "Preserve UPPERCASE ($caps2)",
                            );
                        });
                    } else if app.dialogs.batch_case_mode == CaseMode::SentenceCase {
                        ui.checkbox(
                            &mut app.dialogs.batch_case_sentence_first_only,
                            "Only first letter of field (ignore '.', '!', '?')",
                        );
                    }
                }
                BatchTab::Trim => {
                    render_target_combo(
                        ui,
                        s,
                        s.lbl_target_field,
                        &mut app.dialogs.batch_target,
                        &mut app.dialogs.batch_custom_target,
                    );
                    ui.checkbox(
                        &mut app.dialogs.batch_collapse_spaces,
                        s.lbl_collapse_spaces,
                    );
                }
                BatchTab::SimpleReplace => {
                    render_target_combo(
                        ui,
                        s,
                        s.lbl_target_field,
                        &mut app.dialogs.batch_target,
                        &mut app.dialogs.batch_custom_target,
                    );
                    egui::Grid::new("simple_replace_inputs")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label(s.lbl_find);
                            ui.add(
                                egui::TextEdit::singleline(&mut app.dialogs.batch_find)
                                    .desired_width(340.0),
                            );
                            ui.end_row();
                            ui.label(s.lbl_replace_with);
                            ui.add(
                                egui::TextEdit::singleline(&mut app.dialogs.batch_replace_with)
                                    .desired_width(340.0),
                            );
                            ui.end_row();
                        });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut app.dialogs.batch_replace_cs, s.lbl_case_sensitive);
                        ui.checkbox(&mut app.dialogs.batch_replace_whole, s.lbl_whole_words);
                    });
                }
                BatchTab::Regex => {
                    render_target_combo(
                        ui,
                        s,
                        s.lbl_target_field,
                        &mut app.dialogs.batch_target,
                        &mut app.dialogs.batch_custom_target,
                    );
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
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut app.dialogs.batch_regex_case_insensitive, s.lbl_regex_ci);
                        ui.checkbox(&mut app.dialogs.batch_regex_whole_words, "Whole words (\\b)");
                    });
                }
                BatchTab::Format => {
                    ui.horizontal(|ui| {
                        ui.label(s.lbl_target_field);
                        egui::ComboBox::from_id_salt("format_target_combo")
                            .width(130.0)
                            .selected_text(&app.dialogs.batch_format_any_target)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut app.dialogs.batch_format_any_target,
                                    "_FILENAME".to_string(),
                                    "_FILENAME",
                                );
                                ui.selectable_value(
                                    &mut app.dialogs.batch_format_any_target,
                                    "_DIRECTORY".to_string(),
                                    "_DIRECTORY",
                                );
                                for k in FieldKey::ALL {
                                    let canon = k.canonical_name().to_string();
                                    ui.selectable_value(
                                        &mut app.dialogs.batch_format_any_target,
                                        canon,
                                        s.field_label(k),
                                    );
                                }
                            });
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.batch_format_any_target)
                                .desired_width(140.0)
                                .hint_text("or custom field"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(s.lbl_format_pattern);
                        format_string_field(
                            ui,
                            "batch_fmt",
                            &mut app.dialogs.batch_format_template,
                            320.0,
                            &app.settings.pattern_history,
                            &mut app.settings.favorite_patterns,
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(s.lbl_examples);
                        if ui.small_button("%artist% -> Album Artist").clicked() {
                            app.dialogs.batch_format_any_target = "ALBUMARTIST".to_string();
                            app.dialogs.batch_format_template = "%artist%".to_string();
                        }
                        if ui
                            .small_button("$if(%albumartist%,%albumartist%,%artist%)")
                            .clicked()
                        {
                            app.dialogs.batch_format_any_target = "ALBUMARTIST".to_string();
                            app.dialogs.batch_format_template =
                                "$if(%albumartist%,%albumartist%,%artist%)".to_string();
                        }
                    });
                }
                BatchTab::Guess => {
                    egui::Grid::new("guess_inputs").num_columns(2).show(ui, |ui| {
                        ui.label(s.lbl_guess_source);
                        format_string_field(
                            ui,
                            "guess_src_fmt",
                            &mut app.dialogs.batch_guess_source,
                            340.0,
                            &app.settings.pattern_history,
                            &mut app.settings.favorite_patterns,
                        );
                        ui.end_row();
                        ui.label(s.lbl_guess_pattern);
                        format_string_field(
                            ui,
                            "guess_pat_fmt",
                            &mut app.dialogs.batch_guess_pattern,
                            340.0,
                            &app.settings.pattern_history,
                            &mut app.settings.favorite_patterns,
                        );
                        ui.end_row();
                    });
                }
                BatchTab::Codepage => {
                    render_target_combo(
                        ui,
                        s,
                        s.lbl_target_field,
                        &mut app.dialogs.batch_target,
                        &mut app.dialogs.batch_custom_target,
                    );
                    ui.horizontal(|ui| {
                        ui.label("Source encoding (mojibake -> UTF-8):");
                        egui::ComboBox::from_id_salt("codepage_combo")
                            .selected_text(&app.dialogs.batch_codepage)
                            .show_ui(ui, |ui| {
                                for &cp in SUPPORTED_CODEPAGES {
                                    ui.selectable_value(
                                        &mut app.dialogs.batch_codepage,
                                        cp.to_string(),
                                        cp,
                                    );
                                }
                            });
                    });
                }
                BatchTab::ImportText => {
                    egui::Grid::new("import_text_inputs").num_columns(2).show(ui, |ui| {
                        ui.label("Target Field:");
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("import_text_field_combo")
                                .width(130.0)
                                .selected_text(&app.dialogs.batch_import_field)
                                .show_ui(ui, |ui| {
                                    for name in [
                                        "UNSYNCEDLYRICS",
                                        "COMMENT",
                                        "BIOGRAPHY",
                                        "NOTES",
                                        "DESCRIPTION",
                                    ] {
                                        ui.selectable_value(
                                            &mut app.dialogs.batch_import_field,
                                            name.to_string(),
                                            name,
                                        );
                                    }
                                });
                            ui.add(
                                egui::TextEdit::singleline(&mut app.dialogs.batch_import_field)
                                    .desired_width(140.0)
                                    .hint_text("e.g. UNSYNCEDLYRICS"),
                            );
                        });
                        ui.end_row();
                        ui.label("Text file path/pattern:");
                        ui.horizontal(|ui| {
                            format_string_field(
                                ui,
                                "import_text_pat",
                                &mut app.dialogs.batch_import_pattern,
                                280.0,
                                &app.settings.pattern_history,
                                &mut app.settings.favorite_patterns,
                            );
                            if ui.small_button("Browse...").clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .add_filter("Text / Lyrics", &["txt", "lrc", "nfo", "csv"])
                                    .pick_file()
                            {
                                app.dialogs.batch_import_pattern = path.display().to_string();
                            }
                        });
                        ui.end_row();
                    });
                }
                BatchTab::Cleanup => {
                    ui.horizontal(|ui| {
                        ui.label(s.lbl_cleanup_op);
                        let op_label = match app.dialogs.batch_cleanup_op {
                            CleanupOp::SplitField => "Split field by separator",
                            CleanupOp::MergeDuplicate => "Merge duplicate fields",
                            CleanupOp::RemoveDuplicate => "Remove duplicate fields",
                            CleanupOp::RemoveFields => "Remove fields",
                            CleanupOp::RemoveFieldsExcept => "Remove fields except",
                        };
                        egui::ComboBox::from_id_salt("cleanup_op_combo")
                            .selected_text(op_label)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut app.dialogs.batch_cleanup_op,
                                    CleanupOp::SplitField,
                                    "Split field by separator",
                                );
                                ui.selectable_value(
                                    &mut app.dialogs.batch_cleanup_op,
                                    CleanupOp::MergeDuplicate,
                                    "Merge duplicate fields",
                                );
                                ui.selectable_value(
                                    &mut app.dialogs.batch_cleanup_op,
                                    CleanupOp::RemoveDuplicate,
                                    "Remove duplicate fields",
                                );
                                ui.selectable_value(
                                    &mut app.dialogs.batch_cleanup_op,
                                    CleanupOp::RemoveFields,
                                    "Remove fields",
                                );
                                ui.selectable_value(
                                    &mut app.dialogs.batch_cleanup_op,
                                    CleanupOp::RemoveFieldsExcept,
                                    "Remove fields except",
                                );
                            });
                    });
                    match app.dialogs.batch_cleanup_op {
                        CleanupOp::SplitField | CleanupOp::MergeDuplicate => {
                            ui.horizontal(|ui| {
                                ui.label(s.dlg_ext_field_name);
                                egui::ComboBox::from_id_salt("cleanup_field_combo")
                                    .width(120.0)
                                    .selected_text(&app.dialogs.batch_cleanup_field)
                                    .show_ui(ui, |ui| {
                                        for f in [
                                            "GENRE",
                                            "ARTIST",
                                            "ALBUMARTIST",
                                            "COMPOSER",
                                            "STYLE",
                                            "MOOD",
                                        ] {
                                            ui.selectable_value(
                                                &mut app.dialogs.batch_cleanup_field,
                                                f.to_string(),
                                                f,
                                            );
                                        }
                                    });
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.dialogs.batch_cleanup_field)
                                        .desired_width(120.0),
                                );
                                ui.label(s.lbl_separator);
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.dialogs.batch_cleanup_sep)
                                        .desired_width(80.0),
                                );
                            });
                            if app.dialogs.batch_cleanup_op == CleanupOp::MergeDuplicate {
                                ui.checkbox(
                                    &mut app.dialogs.batch_merge_remove_dupes,
                                    "Remove duplicate values when merging",
                                );
                            }
                        }
                        CleanupOp::RemoveDuplicate => {
                            ui.horizontal(|ui| {
                                ui.label("Field name (empty = all):");
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.dialogs.batch_cleanup_field)
                                        .desired_width(160.0),
                                );
                            });
                        }
                        CleanupOp::RemoveFields | CleanupOp::RemoveFieldsExcept => {
                            ui.horizontal(|ui| {
                                ui.label(s.lbl_fields_csv);
                                ui.add(
                                    egui::TextEdit::singleline(
                                        &mut app.dialogs.batch_cleanup_fields_csv,
                                    )
                                    .desired_width(300.0),
                                );
                            });
                            ui.label(
                                egui::RichText::new(
                                    "Tip: include PICTURE to remove (or keep in 'Remove fields except') embedded cover art.",
                                )
                                .small()
                                .color(ui.visuals().weak_text_color()),
                            );
                        }
                    }
                    ui.add_space(4.0);
                    if ui.button(s.btn_strip_all_tags).clicked() {
                        app.strip_all_tags_selected();
                    }
                }
                BatchTab::ExportPlaylist => {
                    ui.horizontal(|ui| {
                        ui.radio_value(
                            &mut app.dialogs.batch_export_is_playlist,
                            true,
                            "Generate Playlists",
                        );
                        ui.radio_value(
                            &mut app.dialogs.batch_export_is_playlist,
                            false,
                            "Export Metadata Step",
                        );
                    });
                    if app.dialogs.batch_export_is_playlist {
                        ui.horizontal(|ui| {
                            ui.label("Playlist path/name:");
                            format_string_field(
                                ui,
                                "batch_pl_tpl",
                                &mut app.dialogs.batch_playlist_tpl,
                                230.0,
                                &app.settings.pattern_history,
                                &mut app.settings.favorite_patterns,
                            );
                            egui::ComboBox::from_id_salt("batch_pl_fmt")
                                .selected_text(app.dialogs.batch_playlist_fmt.label())
                                .show_ui(ui, |ui| {
                                    for fmt in [
                                        PlaylistFormat::M3u8,
                                        PlaylistFormat::M3u,
                                        PlaylistFormat::Pls,
                                    ] {
                                        ui.selectable_value(
                                            &mut app.dialogs.batch_playlist_fmt,
                                            fmt,
                                            fmt.label(),
                                        );
                                    }
                                });
                            ui.checkbox(&mut app.dialogs.batch_playlist_rel, "Relative");
                        });
                        ui.horizontal(|ui| {
                            ui.label("Title format:");
                            format_string_field(
                                ui,
                                "batch_pl_title",
                                &mut app.dialogs.batch_playlist_title,
                                190.0,
                                &app.settings.pattern_history,
                                &mut app.settings.favorite_patterns,
                            );
                            ui.label("Sort by:");
                            ui.add(
                                egui::TextEdit::singleline(&mut app.dialogs.batch_playlist_sort)
                                    .desired_width(140.0)
                                    .hint_text("e.g. %track%"),
                            );
                        });
                        ui.checkbox(
                            &mut app.dialogs.batch_playlist_no_create_dirs,
                            "Do not create missing directories",
                        );
                    } else {
                        ui.horizontal(|ui| {
                            if !app.dialogs.export_templates.is_empty() {
                                ui.label("Preset (.mte):");
                                egui::ComboBox::from_id_salt("batch_export_mte_combo")
                                    .selected_text("Load .mte template...")
                                    .show_ui(ui, |ui| {
                                        for (name, tpl) in app.dialogs.export_templates.clone() {
                                            if ui.selectable_label(false, &name).clicked() {
                                                let (cleaned, fname, _) =
                                                    strip_filename_directive(&tpl);
                                                app.dialogs.batch_export_script = cleaned;
                                                if let Some(f) = fname {
                                                    app.dialogs.batch_export_output = f;
                                                }
                                            }
                                        }
                                    });
                            }
                            ui.label("Output:");
                            ui.add(
                                egui::TextEdit::singleline(&mut app.dialogs.batch_export_output)
                                    .desired_width(210.0),
                            );
                            ui.checkbox(&mut app.dialogs.batch_export_append, "Append");
                            ui.checkbox(
                                &mut app.dialogs.batch_export_one_per_dir,
                                "One file per dir",
                            );
                        });
                        ui.add(
                            egui::TextEdit::multiline(&mut app.dialogs.batch_export_script)
                                .font(egui::TextStyle::Monospace)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                    }
                }
                BatchTab::CoverActions | BatchTab::Groups => unreachable!(),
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
            let action = app.dialogs.current_batch_action();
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
                            BatchAction::GeneratePlaylistStep { .. }
                                | BatchAction::ExportStep { .. }
                        );
                        let can_run = !changes.is_empty() || (is_export_step && has_targets);
                        let btn_text = if is_export_step {
                            s.btn_apply.to_string()
                        } else {
                            format!("{} ({})", s.btn_apply, changes.len())
                        };
                        if ui
                            .add_enabled(can_run, egui::Button::new(btn_text))
                            .clicked()
                        {
                            *should_apply_single = true;
                        }
                        if allow_add_to_chain
                            && ui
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
}

fn execute_single_batch_action(app: &mut KrateApp, s: &Strings) {
    let action = app.dialogs.current_batch_action();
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
            app.dialogs.batch_error = Some(err);
        }
    }
}

fn show_action_groups_tab(
    app: &mut KrateApp,
    s: &Strings,
    ui: &mut egui::Ui,
    should_apply_groups: &mut Vec<ActionGroup>,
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
                for (idx, grp) in app.settings.action_groups.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut grp.enabled, "");
                        if ui
                            .selectable_label(app.dialogs.selected_group_idx == idx, &grp.name)
                            .clicked()
                        {
                            app.dialogs.selected_group_idx = idx;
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
                    .push(app.settings.action_groups[app.dialogs.selected_group_idx].clone());
            }
            let checked_count = app.settings.action_groups.iter().filter(|g| g.enabled).count();
            if ui
                .add_enabled(checked_count > 0, egui::Button::new(format!("Run Checked ({checked_count})")))
                .clicked()
            {
                for g in &app.settings.action_groups {
                    if g.enabled {
                        should_apply_groups.push(g.clone());
                    }
                }
            }
            if ui.small_button("New +").clicked() {
                app.dialogs.editing_group_idx = None;
                app.dialogs.editing_step_idx = None;
                app.dialogs.editing_step_draft = None;
                app.dialogs.draft_group_name = "New Action Group".to_string();
                app.dialogs.draft_group_actions.clear();
                app.dialogs.draft_disabled_steps.clear();
            }
            if ui
                .add_enabled(groups_len > 0, egui::Button::new("Edit"))
                .clicked()
            {
                let g = &app.settings.action_groups[app.dialogs.selected_group_idx];
                app.dialogs.draft_group_name = g.name.clone();
                app.dialogs.draft_group_actions = g.actions.clone();
                app.dialogs.draft_disabled_steps = g.disabled_steps.clone();
                app.dialogs.editing_group_idx = Some(app.dialogs.selected_group_idx);
            }
            if ui
                .add_enabled(groups_len > 0, egui::Button::new("Duplicate"))
                .clicked()
            {
                let mut copy = app.settings.action_groups[app.dialogs.selected_group_idx].clone();
                copy.name = format!("{} (Copy)", copy.name);
                sync_action_group_mta(&default_actions_dir(), &copy);
                app.settings.action_groups.push(copy);
                app.dialogs.selected_group_idx = app.settings.action_groups.len() - 1;
            }
            if small_icon_button(ui, IconKind::ArrowUp, groups_len > 1 && app.dialogs.selected_group_idx > 0)
                .on_hover_text("Move group up")
                .clicked()
            {
                let idx = app.dialogs.selected_group_idx;
                app.settings.action_groups.swap(idx, idx - 1);
                app.dialogs.selected_group_idx = idx - 1;
            }
            if small_icon_button(
                ui,
                IconKind::ArrowDown,
                groups_len > 1 && app.dialogs.selected_group_idx + 1 < groups_len,
            )
            .on_hover_text("Move group down")
            .clicked()
            {
                let idx = app.dialogs.selected_group_idx;
                app.settings.action_groups.swap(idx, idx + 1);
                app.dialogs.selected_group_idx = idx + 1;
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
                    app.dialogs.selected_group_idx = 0;
                    app.dialogs.editing_group_idx = None;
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
                    .remove(app.dialogs.selected_group_idx);
                delete_action_group_mta(&default_actions_dir(), &removed.name);
                if app.dialogs.editing_group_idx == Some(app.dialogs.selected_group_idx) {
                    app.dialogs.editing_group_idx = None;
                    app.dialogs.editing_step_idx = None;
                    app.dialogs.editing_step_draft = None;
                }
                if app.dialogs.selected_group_idx >= app.settings.action_groups.len() {
                    app.dialogs.selected_group_idx =
                        app.settings.action_groups.len().saturating_sub(1);
                }
            }
            if ui.small_button("Preview Group").clicked() {
                app.dialogs.group_preview_open = !app.dialogs.group_preview_open;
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
                    if let Some(grp) = app.settings.action_groups.get(app.dialogs.selected_group_idx) {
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
                            app.dialogs.batch_error = None;
                        }
                        Err(e) => {
                            app.dialogs.batch_error = Some(e);
                        }
                    }
                }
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
        cols[1].horizontal(|ui| {
            ui.label(egui::RichText::new(s.grp_draft_steps).small());
            ui.menu_button("+ Add action", |ui| {
                for choice in QuickActionChoice::ALL {
                    if ui.button(choice.label()).clicked() {
                        let new_act = default_action_for_choice(choice);
                        app.dialogs.draft_group_actions.push(new_act.clone());
                        let new_idx = app.dialogs.draft_group_actions.len() - 1;
                        app.dialogs.editing_step_idx = Some(new_idx);
                        app.dialogs.editing_step_draft = Some(new_act);
                        ui.close();
                    }
                }
            });
        });
        let mut remove_draft_idx: Option<usize> = None;
        let mut dup_draft_idx: Option<usize> = None;
        let mut swap_draft: Option<(usize, usize)> = None;
        let mut start_edit_step: Option<usize> = None;
        let draft_len = app.dialogs.draft_group_actions.len();
        for (i, act) in app.dialogs.draft_group_actions.iter().enumerate() {
            let mut step_enabled = !app.dialogs.draft_disabled_steps.contains(&i);
            cols[1].horizontal(|ui| {
                if ui.checkbox(&mut step_enabled, "").changed() {
                    if step_enabled {
                        app.dialogs.draft_disabled_steps.retain(|&x| x != i);
                    } else if !app.dialogs.draft_disabled_steps.contains(&i) {
                        app.dialogs.draft_disabled_steps.push(i);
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
            && let Some(act) = app.dialogs.draft_group_actions.get(idx).cloned()
        {
            app.dialogs.draft_group_actions.insert(idx + 1, act);
        }
        if let Some(idx) = start_edit_step
            && let Some(act) = app.dialogs.draft_group_actions.get(idx).cloned()
        {
            app.dialogs.editing_step_idx = Some(idx);
            app.dialogs.editing_step_draft = Some(act);
        }
        if let Some((a, b)) = swap_draft {
            app.dialogs.draft_group_actions.swap(a, b);
            app.dialogs.editing_step_idx = None;
            app.dialogs.editing_step_draft = None;
        }
        if let Some(idx) = remove_draft_idx {
            app.dialogs.draft_group_actions.remove(idx);
            app.dialogs.draft_disabled_steps.retain(|&x| x != idx);
            for d in &mut app.dialogs.draft_disabled_steps {
                if *d > idx {
                    *d -= 1;
                }
            }
            if app.dialogs.editing_step_idx == Some(idx) {
                app.dialogs.editing_step_idx = None;
                app.dialogs.editing_step_draft = None;
            }
        }

        if let (Some(step_idx), Some(step_draft)) = (
            app.dialogs.editing_step_idx,
            app.dialogs.editing_step_draft.as_mut(),
        ) {
            let mut commit_step = false;
            let mut cancel_step = false;
            egui::Frame::group(cols[1].style()).show(&mut cols[1], |ui| {
                ui.strong(format!("Edit Step #{}", step_idx + 1));
                render_inline_step_editor(
                    ui,
                    s,
                    step_draft,
                    &mut app.dialogs.editing_step_custom_target,
                    &app.dialogs.export_templates,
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
                if let Some(updated) = app.dialogs.editing_step_draft.take()
                    && step_idx < app.dialogs.draft_group_actions.len()
                {
                    app.dialogs.draft_group_actions[step_idx] = updated;
                }
                app.dialogs.editing_step_idx = None;
            } else if cancel_step {
                app.dialogs.editing_step_idx = None;
                app.dialogs.editing_step_draft = None;
            }
        }

        cols[1].horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.draft_group_name)
                    .desired_width(160.0)
                    .hint_text(s.grp_new_name_hint),
            );
            let can_save = !app.dialogs.draft_group_name.trim().is_empty()
                && !app.dialogs.draft_group_actions.is_empty();
            let btn_lbl = if app.dialogs.editing_group_idx.is_some() {
                "Update Group"
            } else {
                s.grp_save_btn
            };
            if ui.add_enabled(can_save, egui::Button::new(btn_lbl)).clicked() {
                let grp = ActionGroup {
                    name: app.dialogs.draft_group_name.trim().to_string(),
                    actions: std::mem::take(&mut app.dialogs.draft_group_actions),
                    enabled: true,
                    disabled_steps: std::mem::take(&mut app.dialogs.draft_disabled_steps),
                };
                sync_action_group_mta(&default_actions_dir(), &grp);
                app.dialogs.draft_group_name.clear();
                app.dialogs.editing_step_idx = None;
                app.dialogs.editing_step_draft = None;
                if let Some(edit_idx) = app.dialogs.editing_group_idx.take()
                    && edit_idx < app.settings.action_groups.len()
                {
                    let old_name = app.settings.action_groups[edit_idx].name.clone();
                    if !old_name.eq_ignore_ascii_case(&grp.name) {
                        delete_action_group_mta(&default_actions_dir(), &old_name);
                    }
                    app.settings.action_groups[edit_idx] = grp;
                    app.dialogs.selected_group_idx = edit_idx;
                } else {
                    app.settings.action_groups.push(grp);
                    app.dialogs.selected_group_idx = app.settings.action_groups.len() - 1;
                }
            }
            if app.dialogs.editing_group_idx.is_some() && ui.small_button("Cancel").clicked() {
                app.dialogs.editing_group_idx = None;
                app.dialogs.editing_step_idx = None;
                app.dialogs.editing_step_draft = None;
                app.dialogs.draft_group_name.clear();
                app.dialogs.draft_group_actions.clear();
            }
        });
    });

    if app.dialogs.group_preview_open
        && let Some(grp) = app.settings.action_groups.get(app.dialogs.selected_group_idx)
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

    if let Some(err) = &app.dialogs.batch_error {
        ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
    }
}

fn default_action_for_choice(choice: QuickActionChoice) -> BatchAction {
    match choice {
        QuickActionChoice::AdjustCover => BatchAction::Cover(CoverBatchAction::AdjustCover {
            max_dim: Some(1000),
            target_format: CoverTargetFormat::Jpeg,
            quality: 90,
            max_size_kb: None,
            filter_kind: None,
        }),
        QuickActionChoice::CaseConversion => BatchAction::ChangeCase {
            target: FieldTarget::AllTextFields,
            mode: CaseMode::TitleCase,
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
        QuickActionChoice::RemoveDuplicateFields => BatchAction::RemoveDuplicateFields {
            field_name: None,
        },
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

fn render_inline_step_editor(
    ui: &mut egui::Ui,
    s: &Strings,
    act: &mut BatchAction,
    custom_buf: &mut String,
    export_templates: &[(String, String)],
) {
    match act {
        BatchAction::ChangeCase { target, mode } => {
            render_target_combo_id(ui, s, "Target:", "inline_step_target", target, custom_buf);
            ui.horizontal_wrapped(|ui| {
                for m in [
                    CaseMode::TitleCase,
                    CaseMode::Upper,
                    CaseMode::Lower,
                    CaseMode::SentenceCase,
                ] {
                    ui.radio_value(mode, m, m.label());
                }
            });
        }
        BatchAction::ChangeCaseCustom {
            target,
            mode,
            word_delimiters,
            preserve_uppercase,
            sentence_first_only,
        } => {
            render_target_combo_id(ui, s, "Target:", "inline_step_target", target, custom_buf);
            ui.horizontal_wrapped(|ui| {
                for m in [
                    CaseMode::TitleCase,
                    CaseMode::Upper,
                    CaseMode::Lower,
                    CaseMode::SentenceCase,
                ] {
                    ui.radio_value(mode, m, m.label());
                }
            });
            ui.horizontal(|ui| {
                ui.label("Delimiters:");
                ui.add(egui::TextEdit::singleline(word_delimiters).desired_width(100.0));
                ui.checkbox(preserve_uppercase, "Keep UPPER");
                ui.checkbox(sentence_first_only, "First only");
            });
        }
        BatchAction::TrimWhitespace {
            target,
            collapse_inner,
        } => {
            render_target_combo_id(ui, s, "Target:", "inline_step_target", target, custom_buf);
            ui.checkbox(collapse_inner, "Collapse inner spaces");
        }
        BatchAction::SimpleReplace {
            target,
            find,
            replace,
            case_sensitive,
            whole_words,
        } => {
            render_target_combo_id(ui, s, "Target:", "inline_step_target", target, custom_buf);
            ui.horizontal(|ui| {
                ui.label("Find:");
                ui.add(egui::TextEdit::singleline(find).desired_width(120.0));
                ui.label("Replace:");
                ui.add(egui::TextEdit::singleline(replace).desired_width(120.0));
            });
            ui.horizontal(|ui| {
                ui.checkbox(case_sensitive, "Case sensitive");
                ui.checkbox(whole_words, "Whole words");
            });
        }
        BatchAction::RegexReplace {
            target,
            pattern,
            replacement,
            case_insensitive,
            whole_words,
        } => {
            render_target_combo_id(ui, s, "Target:", "inline_step_target", target, custom_buf);
            ui.horizontal(|ui| {
                ui.label("Regex:");
                ui.add(egui::TextEdit::singleline(pattern).desired_width(140.0));
                ui.label("Repl:");
                ui.add(egui::TextEdit::singleline(replacement).desired_width(120.0));
            });
            ui.horizontal(|ui| {
                ui.checkbox(case_insensitive, "Ignore case");
                ui.checkbox(whole_words, "Whole words");
            });
        }
        BatchAction::FormatField {
            target,
            template,
            pad_track,
        } => {
            ui.horizontal(|ui| {
                ui.label("Field:");
                egui::ComboBox::from_id_salt("inline_fmt_field_combo")
                    .selected_text(target.canonical_name())
                    .show_ui(ui, |ui| {
                        for k in FieldKey::ALL {
                            ui.selectable_value(target, k, k.canonical_name());
                        }
                    });
                ui.label("Format:");
                ui.add(egui::TextEdit::singleline(template).desired_width(210.0));
                ui.checkbox(pad_track, "Pad track");
            });
        }
        BatchAction::FormatAnyField {
            field_name,
            template,
            pad_track,
        } => {
            ui.horizontal(|ui| {
                ui.label("Field:");
                ui.add(egui::TextEdit::singleline(field_name).desired_width(100.0));
                ui.label("Format:");
                ui.add(egui::TextEdit::singleline(template).desired_width(180.0));
                ui.checkbox(pad_track, "Pad");
            });
        }
        BatchAction::GuessValues {
            source_template,
            target_pattern,
        } => {
            ui.horizontal(|ui| {
                ui.label("Source:");
                ui.add(egui::TextEdit::singleline(source_template).desired_width(120.0));
                ui.label("Pattern:");
                ui.add(egui::TextEdit::singleline(target_pattern).desired_width(160.0));
            });
        }
        BatchAction::ConvertCodepage { target, codepage } => {
            render_target_combo_id(ui, s, "Target:", "inline_step_target", target, custom_buf);
            ui.horizontal(|ui| {
                ui.label("Codepage:");
                egui::ComboBox::from_id_salt("inline_cp_combo")
                    .selected_text(codepage.as_str())
                    .show_ui(ui, |ui| {
                        for &cp in SUPPORTED_CODEPAGES {
                            ui.selectable_value(codepage, cp.to_string(), cp);
                        }
                    });
            });
        }
        BatchAction::ImportTextFile {
            target_field,
            file_pattern,
        } => {
            ui.horizontal(|ui| {
                ui.label("Field:");
                ui.add(egui::TextEdit::singleline(target_field).desired_width(100.0));
                ui.label("Pattern:");
                ui.add(egui::TextEdit::singleline(file_pattern).desired_width(160.0));
            });
        }
        BatchAction::SplitFieldBySeparator {
            field_name,
            separator,
        } => {
            ui.horizontal(|ui| {
                ui.label("Field:");
                ui.add(egui::TextEdit::singleline(field_name).desired_width(110.0));
                ui.label("Sep:");
                ui.add(egui::TextEdit::singleline(separator).desired_width(70.0));
            });
        }
        BatchAction::MergeDuplicateFields {
            field_name,
            separator,
            remove_duplicates,
        } => {
            ui.horizontal(|ui| {
                ui.label("Field:");
                ui.add(egui::TextEdit::singleline(field_name).desired_width(110.0));
                ui.label("Sep:");
                ui.add(egui::TextEdit::singleline(separator).desired_width(70.0));
                ui.checkbox(remove_duplicates, "Deduplicate");
            });
        }
        BatchAction::RemoveDuplicateFields { field_name } => {
            let mut buf = field_name.clone().unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label("Field (empty = all):");
                if ui.add(egui::TextEdit::singleline(&mut buf).desired_width(160.0)).changed() {
                    let t = buf.trim().to_ascii_uppercase();
                    *field_name = (!t.is_empty()).then_some(t);
                }
            });
        }
        BatchAction::RemoveFields { fields } => {
            let mut csv = fields.join(", ");
            ui.horizontal(|ui| {
                ui.label("Remove fields (CSV):");
                if ui.add(egui::TextEdit::singleline(&mut csv).desired_width(240.0)).changed() {
                    *fields = csv
                        .split(',')
                        .map(|x| x.trim().to_ascii_uppercase())
                        .filter(|x| !x.is_empty())
                        .collect();
                }
            });
        }
        BatchAction::RemoveFieldsExcept { keep_fields } => {
            let mut csv = keep_fields.join(", ");
            ui.horizontal(|ui| {
                ui.label("Keep fields (CSV):");
                if ui.add(egui::TextEdit::singleline(&mut csv).desired_width(240.0)).changed() {
                    *keep_fields = csv
                        .split(',')
                        .map(|x| x.trim().to_ascii_uppercase())
                        .filter(|x| !x.is_empty())
                        .collect();
                }
            });
        }
        BatchAction::GeneratePlaylistStep {
            template_path,
            format,
            relative_paths,
            title_template,
            sort_pattern,
            no_create_dirs,
        } => {
            ui.horizontal(|ui| {
                ui.label("Path:");
                ui.add(egui::TextEdit::singleline(template_path).desired_width(160.0));
                egui::ComboBox::from_id_salt("inline_pl_fmt")
                    .selected_text(format.label())
                    .show_ui(ui, |ui| {
                        for fmt in [PlaylistFormat::M3u8, PlaylistFormat::M3u, PlaylistFormat::Pls] {
                            ui.selectable_value(format, fmt, fmt.label());
                        }
                    });
                ui.checkbox(relative_paths, "Relative");
            });
            ui.horizontal(|ui| {
                ui.label("Title:");
                ui.add(egui::TextEdit::singleline(title_template).desired_width(130.0));
                ui.label("Sort:");
                ui.add(egui::TextEdit::singleline(sort_pattern).desired_width(90.0));
                ui.checkbox(no_create_dirs, "No mkdir");
            });
        }
        BatchAction::ExportStep {
            script,
            output_path_pattern,
            append,
            one_file_per_dir,
        } => {
            ui.horizontal(|ui| {
                if !export_templates.is_empty() {
                    egui::ComboBox::from_id_salt("inline_export_mte")
                        .selected_text(".mte...")
                        .show_ui(ui, |ui| {
                            for (name, tpl) in export_templates {
                                if ui.selectable_label(false, name).clicked() {
                                    let (cleaned, fname, _) = strip_filename_directive(tpl);
                                    *script = cleaned;
                                    if let Some(f) = fname {
                                        *output_path_pattern = f;
                                    }
                                }
                            }
                        });
                }
                ui.label("Out:");
                ui.add(egui::TextEdit::singleline(output_path_pattern).desired_width(150.0));
                ui.checkbox(append, "Append");
                ui.checkbox(one_file_per_dir, "Per dir");
            });
            ui.add(
                egui::TextEdit::multiline(script)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
        }
        BatchAction::Cover(cov) => match cov {
            CoverBatchAction::ImportFromFile {
                pattern,
                pic_type,
                delete_existing,
            } => {
                ui.horizontal(|ui| {
                    ui.label("File:");
                    ui.add(egui::TextEdit::singleline(pattern).desired_width(150.0));
                    egui::ComboBox::from_id_salt("inline_cov_imp_type")
                        .selected_text(pic_type.label())
                        .show_ui(ui, |ui| {
                            for k in CoverKind::ALL {
                                ui.selectable_value(pic_type, k, k.label());
                            }
                        });
                    ui.checkbox(delete_existing, "Delete existing");
                });
            }
            CoverBatchAction::ExportToFile {
                pattern,
                filter_kind,
                export_all,
                overwrite_mode,
                skip_duplicates,
            } => {
                ui.horizontal(|ui| {
                    ui.label("File:");
                    ui.add(egui::TextEdit::singleline(pattern).desired_width(140.0));
                    let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                    egui::ComboBox::from_id_salt("inline_cov_exp_fk")
                        .selected_text(fk_lbl)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(filter_kind, None, "Any");
                            for k in CoverKind::ALL {
                                ui.selectable_value(filter_kind, Some(k), k.label());
                            }
                        });
                });
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("inline_cov_exp_ow")
                        .selected_text(overwrite_mode.label())
                        .show_ui(ui, |ui| {
                            for m in [
                                CoverExportOverwrite::Rename,
                                CoverExportOverwrite::Overwrite,
                                CoverExportOverwrite::Skip,
                            ] {
                                ui.selectable_value(overwrite_mode, m, m.label());
                            }
                        });
                    ui.checkbox(export_all, "All");
                    ui.checkbox(skip_duplicates, "Skip dupes");
                });
            }
            CoverBatchAction::AdjustCover {
                max_dim,
                target_format,
                quality,
                max_size_kb,
                filter_kind,
            } => {
                let mut dim_val = max_dim.unwrap_or(0);
                let mut kb_val = max_size_kb.unwrap_or(0);
                ui.horizontal(|ui| {
                    ui.label("Max px:");
                    if ui.add(egui::DragValue::new(&mut dim_val).range(0..=4096)).changed() {
                        *max_dim = (dim_val > 0).then_some(dim_val);
                    }
                    ui.label("Max KB:");
                    if ui.add(egui::DragValue::new(&mut kb_val).range(0..=20480)).changed() {
                        *max_size_kb = (kb_val > 0).then_some(kb_val);
                    }
                    ui.label("Q:");
                    ui.add(egui::DragValue::new(quality).range(10..=100));
                });
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("inline_cov_adj_fmt")
                        .selected_text(target_format.label())
                        .show_ui(ui, |ui| {
                            for fmt in [
                                CoverTargetFormat::KeepOriginal,
                                CoverTargetFormat::Jpeg,
                                CoverTargetFormat::Png,
                            ] {
                                ui.selectable_value(target_format, fmt, fmt.label());
                            }
                        });
                    let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                    egui::ComboBox::from_id_salt("inline_cov_adj_fk")
                        .selected_text(fk_lbl)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(filter_kind, None, "Any");
                            for k in CoverKind::ALL {
                                ui.selectable_value(filter_kind, Some(k), k.label());
                            }
                        });
                });
            }
            CoverBatchAction::SetCoverProperties {
                pic_type,
                description,
                update_type,
                filter_kind,
            } => {
                ui.horizontal(|ui| {
                    ui.checkbox(update_type, "Type:");
                    if *update_type {
                        egui::ComboBox::from_id_salt("inline_cov_prop_type")
                            .selected_text(pic_type.label())
                            .show_ui(ui, |ui| {
                                for k in CoverKind::ALL {
                                    ui.selectable_value(pic_type, k, k.label());
                                }
                            });
                    }
                    let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                    egui::ComboBox::from_id_salt("inline_cov_prop_fk")
                        .selected_text(fk_lbl)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(filter_kind, None, "Any");
                            for k in CoverKind::ALL {
                                ui.selectable_value(filter_kind, Some(k), k.label());
                            }
                        });
                });
                let mut has_desc = description.is_some();
                let mut desc_buf = description.clone().unwrap_or_default();
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut has_desc, "Set description:").changed() {
                        *description = has_desc.then_some(desc_buf.clone());
                    }
                    if has_desc
                        && ui.add(egui::TextEdit::singleline(&mut desc_buf).desired_width(180.0)).changed()
                    {
                        *description = Some(desc_buf);
                    }
                });
            }
        },
    }
}

fn show_cover_actions_tab(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    let op_label = match app.dialogs.cover_batch_op {
        CoverBatchOp::ImportFromFile => "Import cover from file",
        CoverBatchOp::ExportToFile => "Export cover to file",
        CoverBatchOp::AdjustCover => "Adjust cover (resize / format)",
        CoverBatchOp::SetProperties => "Set cover properties",
    };
    ui.horizontal(|ui| {
        ui.label(s.lbl_cover_op);
        egui::ComboBox::from_id_salt("cover_batch_op_combo")
            .selected_text(op_label)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut app.dialogs.cover_batch_op,
                    CoverBatchOp::ImportFromFile,
                    "Import cover from file",
                );
                ui.selectable_value(
                    &mut app.dialogs.cover_batch_op,
                    CoverBatchOp::ExportToFile,
                    "Export cover to file",
                );
                ui.selectable_value(
                    &mut app.dialogs.cover_batch_op,
                    CoverBatchOp::AdjustCover,
                    "Adjust cover (resize / format)",
                );
                ui.selectable_value(
                    &mut app.dialogs.cover_batch_op,
                    CoverBatchOp::SetProperties,
                    "Set cover properties",
                );
            });
    });

    ui.add_space(6.0);
    match app.dialogs.cover_batch_op {
        CoverBatchOp::ImportFromFile => {
            ui.horizontal(|ui| {
                ui.label(s.lbl_cover_file_pattern);
                format_string_field(
                    ui,
                    "cov_imp_pat",
                    &mut app.dialogs.cover_batch_pattern,
                    240.0,
                    &app.settings.pattern_history,
                    &mut app.settings.favorite_patterns,
                );
            });
            ui.horizontal(|ui| {
                ui.label(s.editor_cover_kind);
                egui::ComboBox::from_id_salt("cover_batch_kind_combo")
                    .selected_text(app.dialogs.cover_batch_kind.label())
                    .show_ui(ui, |ui| {
                        for kind in CoverKind::ALL {
                            ui.selectable_value(
                                &mut app.dialogs.cover_batch_kind,
                                kind,
                                kind.label(),
                            );
                        }
                    });
                ui.checkbox(
                    &mut app.dialogs.cover_import_delete_existing,
                    "Delete existing cover art before importing",
                );
            });
        }
        CoverBatchOp::SetProperties => {
            ui.horizontal(|ui| {
                ui.checkbox(&mut app.dialogs.cover_props_update_type, s.editor_cover_kind);
                if app.dialogs.cover_props_update_type {
                    egui::ComboBox::from_id_salt("cover_batch_kind_combo")
                        .selected_text(app.dialogs.cover_batch_kind.label())
                        .show_ui(ui, |ui| {
                            for kind in CoverKind::ALL {
                                ui.selectable_value(
                                    &mut app.dialogs.cover_batch_kind,
                                    kind,
                                    kind.label(),
                                );
                            }
                        });
                }
                ui.label("Only source type:");
                let fk_lbl = app
                    .dialogs
                    .cover_props_filter
                    .map(|k| k.label())
                    .unwrap_or("Any");
                egui::ComboBox::from_id_salt("cover_props_filter_combo")
                    .selected_text(fk_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.dialogs.cover_props_filter, None, "Any");
                        for kind in CoverKind::ALL {
                            ui.selectable_value(
                                &mut app.dialogs.cover_props_filter,
                                Some(kind),
                                kind.label(),
                            );
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut app.dialogs.cover_props_set_desc, "Set description:");
                if app.dialogs.cover_props_set_desc {
                    format_string_field(
                        ui,
                        "cov_prop_desc",
                        &mut app.dialogs.cover_props_desc,
                        250.0,
                        &app.settings.pattern_history,
                        &mut app.settings.favorite_patterns,
                    );
                }
            });
        }
        CoverBatchOp::ExportToFile => {
            ui.horizontal(|ui| {
                ui.label(s.lbl_cover_file_pattern);
                format_string_field(
                    ui,
                    "cov_exp_pat",
                    &mut app.dialogs.cover_batch_pattern,
                    240.0,
                    &app.settings.pattern_history,
                    &mut app.settings.favorite_patterns,
                );
            });
            ui.horizontal(|ui| {
                ui.label("Filter cover type:");
                let fk_lbl = app
                    .dialogs
                    .cover_export_filter
                    .map(|k| k.label())
                    .unwrap_or("Any");
                egui::ComboBox::from_id_salt("cover_export_filter_combo")
                    .selected_text(fk_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.dialogs.cover_export_filter, None, "Any");
                        for kind in CoverKind::ALL {
                            ui.selectable_value(
                                &mut app.dialogs.cover_export_filter,
                                Some(kind),
                                kind.label(),
                            );
                        }
                    });
                ui.checkbox(&mut app.dialogs.cover_export_all, "Export all embedded covers");
            });
            ui.horizontal(|ui| {
                ui.label("If file exists:");
                egui::ComboBox::from_id_salt("cover_export_ow_combo")
                    .selected_text(app.dialogs.cover_export_overwrite.label())
                    .show_ui(ui, |ui| {
                        for m in [
                            CoverExportOverwrite::Rename,
                            CoverExportOverwrite::Overwrite,
                            CoverExportOverwrite::Skip,
                        ] {
                            ui.selectable_value(&mut app.dialogs.cover_export_overwrite, m, m.label());
                        }
                    });
                ui.checkbox(
                    &mut app.dialogs.cover_export_skip_duplicates,
                    "Do not export duplicate covers",
                );
            });
        }
        CoverBatchOp::AdjustCover => {
            ui.horizontal(|ui| {
                ui.label(s.lbl_cover_max_dim);
                ui.add(
                    egui::DragValue::new(&mut app.dialogs.cover_batch_max_dim).range(0..=4096),
                );
                ui.label("Max KB (0 = unlimited):");
                ui.add(
                    egui::DragValue::new(&mut app.dialogs.cover_adjust_max_size_kb)
                        .range(0..=20480),
                );
            });
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("cover_adjust_fmt_combo")
                    .selected_text(app.dialogs.cover_adjust_format.label())
                    .show_ui(ui, |ui| {
                        for fmt in [
                            CoverTargetFormat::KeepOriginal,
                            CoverTargetFormat::Jpeg,
                            CoverTargetFormat::Png,
                        ] {
                            ui.selectable_value(
                                &mut app.dialogs.cover_adjust_format,
                                fmt,
                                fmt.label(),
                            );
                        }
                    });
                ui.label(s.lbl_cover_quality);
                ui.add(
                    egui::DragValue::new(&mut app.dialogs.cover_batch_quality).range(10..=100),
                );
                ui.label("Filter cover type:");
                let fk_lbl = app
                    .dialogs
                    .cover_adjust_filter
                    .map(|k| k.label())
                    .unwrap_or("Any");
                egui::ComboBox::from_id_salt("cover_adjust_filter_combo")
                    .selected_text(fk_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut app.dialogs.cover_adjust_filter, None, "Any");
                        for kind in CoverKind::ALL {
                            ui.selectable_value(
                                &mut app.dialogs.cover_adjust_filter,
                                Some(kind),
                                kind.label(),
                            );
                        }
                    });
            });
        }
    }

    ui.separator();
    let targets: Vec<crate::core::model::Track> =
        app.target_tracks_for_tool().into_iter().cloned().collect();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !targets.is_empty(),
                egui::Button::new(format!("{} ({})", s.btn_run_cover_action, targets.len())),
            )
            .clicked()
        {
            let action = app.dialogs.current_cover_action();
            app.worker.send(WorkerCommand::RunCoverBatch {
                tracks: targets,
                action,
            });
            app.status_message = "Running cover batch action...".to_string();
        }
        if ui
            .button(s.btn_add_to_chain)
            .on_hover_text(s.tip_add_to_chain)
            .clicked()
        {
            let act = crate::core::actions::BatchAction::Cover(app.dialogs.current_cover_action());
            app.dialogs.draft_group_actions.push(act);
            app.dialogs.batch_tab = BatchTab::Groups;
        }
        if ui.button(s.btn_close).clicked() {
            app.dialogs.active = ActiveDialog::None;
        }
    });
}

fn render_target_combo(
    ui: &mut egui::Ui,
    s: &Strings,
    label: &str,
    target: &mut FieldTarget,
    custom_buf: &mut String,
) {
    render_target_combo_id(ui, s, label, "batch_field_target", target, custom_buf);
}

fn render_target_combo_id(
    ui: &mut egui::Ui,
    s: &Strings,
    label: &str,
    id_salt: &str,
    target: &mut FieldTarget,
    custom_buf: &mut String,
) {
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(s.field_target_label(target))
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    target,
                    FieldTarget::AllTextFields,
                    s.field_target_label(&FieldTarget::AllTextFields),
                );
                ui.selectable_value(
                    target,
                    FieldTarget::AllWithFilename,
                    s.field_target_label(&FieldTarget::AllWithFilename),
                );
                ui.selectable_value(
                    target,
                    FieldTarget::Filename,
                    s.field_target_label(&FieldTarget::Filename),
                );
                for k in FieldKey::ALL {
                    ui.selectable_value(target, FieldTarget::Single(k), s.field_label(k));
                }
                ui.selectable_value(
                    target,
                    FieldTarget::Custom(custom_buf.trim().to_ascii_uppercase()),
                    "Custom Field...",
                );
            });
        if matches!(target, FieldTarget::Custom(_))
            && ui
                .add(
                    egui::TextEdit::singleline(custom_buf)
                        .desired_width(140.0)
                        .hint_text("e.g. PUBLISHER"),
                )
                .changed()
        {
            *target = FieldTarget::Custom(custom_buf.trim().to_ascii_uppercase());
        }
    });
}
