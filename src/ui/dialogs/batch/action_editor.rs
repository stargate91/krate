use eframe::egui;

use crate::core::actions::{BatchAction, CaseMode, FieldTarget, SUPPORTED_CODEPAGES};
use crate::core::export::{PlaylistFormat, strip_filename_directive};
use crate::core::i18n::Strings;
use crate::core::model::FieldKey;
use crate::ui::dialogs::{
    PatternHelperKind, format_pattern_field_with_kind, render_mp3tag_field_combo,
};

use super::cover_editor::render_cover_action_editor;

pub(super) enum ActionEditorEvent {
    BrowseImportTextFile,
}

pub(super) struct PatternFieldCtx<'a> {
    pub history: &'a [String],
    pub favorites: &'a mut Vec<String>,
}

const LABEL_COL_W: f32 = 132.0;

pub(super) fn form_control_width(ui: &egui::Ui) -> f32 {
    (ui.available_width() - LABEL_COL_W - 12.0).max(220.0)
}

pub(super) fn render_pattern_input(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    width: f32,
    pat_ctx: &mut Option<PatternFieldCtx<'_>>,
) {
    if let Some(ctx) = pat_ctx.as_mut() {
        format_pattern_field_with_kind(
            ui,
            id_salt,
            value,
            width,
            ctx.history,
            ctx.favorites,
            PatternHelperKind::FullTagsAndFunctions,
        );
    } else {
        ui.add(egui::TextEdit::singleline(value).desired_width(width));
    }
}

fn field_target_to_string(target: &FieldTarget) -> String {
    match target {
        FieldTarget::AllWithFilename => "_ALL".to_string(),
        FieldTarget::AllTextFields => "_TAG".to_string(),
        FieldTarget::Filename => "_FILENAME".to_string(),
        FieldTarget::Directory => "_DIRECTORY".to_string(),
        FieldTarget::Single(k) => k.canonical_name().to_string(),
        FieldTarget::Custom(name) => name.clone(),
    }
}

fn string_to_field_target(raw: &str) -> FieldTarget {
    let upper = raw.trim().to_ascii_uppercase();
    match upper.as_str() {
        "_ALL" => FieldTarget::AllWithFilename,
        "_TAG" => FieldTarget::AllTextFields,
        "_FILENAME" => FieldTarget::Filename,
        "_DIRECTORY" => FieldTarget::Directory,
        _ => FieldKey::ALL
            .iter()
            .find(|k| k.canonical_name() == upper)
            .copied()
            .map(FieldTarget::Single)
            .unwrap_or(FieldTarget::Custom(upper)),
    }
}

pub(super) fn render_target_combo_rows(
    ui: &mut egui::Ui,
    _s: &Strings,
    label: &str,
    id_salt: &str,
    ctrl_w: f32,
    target: &mut FieldTarget,
    custom_buf: &mut String,
) {
    ui.label(label);
    let mut buf = field_target_to_string(target);
    if render_mp3tag_field_combo(
        ui,
        id_salt,
        ctrl_w,
        &mut buf,
        &["_ALL", "_DIRECTORY", "_FILENAME", "_TAG"],
        "_TAG, TITLE, ARTIST, ...",
    )
    .changed()
        || buf != field_target_to_string(target)
    {
        *target = string_to_field_target(&buf);
        if let FieldTarget::Custom(ref c) = *target {
            *custom_buf = c.clone();
        }
    }
    ui.end_row();
}

fn render_field_name_combo(
    ui: &mut egui::Ui,
    id_salt: &str,
    ctrl_w: f32,
    field_name: &mut String,
    presets: &[&str],
    _include_standard_fields: bool,
    hint: &str,
) {
    render_mp3tag_field_combo(ui, id_salt, ctrl_w, field_name, presets, hint);
}

pub(super) fn render_batch_action_editor(
    ui: &mut egui::Ui,
    s: &Strings,
    id_prefix: &str,
    act: &mut BatchAction,
    custom_buf: &mut String,
    export_templates: &[(String, String)],
    mut pat_ctx: Option<PatternFieldCtx<'_>>,
) -> Option<ActionEditorEvent> {
    let mut event = None;
    let ctrl_w = form_control_width(ui);

    match act {
        BatchAction::ChangeCaseCustom {
            target,
            mode,
            word_delimiters,
            preserve_uppercase,
            sentence_first_only,
        } => {
            egui::Grid::new(format!("{id_prefix}_case_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    render_target_combo_rows(
                        ui,
                        s,
                        s.lbl_target_field,
                        &format!("{id_prefix}_case_target"),
                        ctrl_w,
                        target,
                        custom_buf,
                    );
                    ui.label("Case mode:");
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            for m in [
                                CaseMode::TitleCase,
                                CaseMode::Upper,
                                CaseMode::Lower,
                                CaseMode::SentenceCase,
                            ] {
                                ui.radio_value(mode, m, s.case_mode_label(m));
                            }
                        });
                    });
                    ui.end_row();
                    if *mode == CaseMode::TitleCase {
                        ui.label("Word delimiters:");
                        ui.add(
                            egui::TextEdit::singleline(word_delimiters)
                                .desired_width(ctrl_w)
                                .hint_text("blank = default, e.g. ([/-."),
                        );
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(preserve_uppercase, "Preserve UPPERCASE ($caps2)");
                        ui.end_row();
                    } else if *mode == CaseMode::SentenceCase {
                        ui.label("");
                        ui.checkbox(
                            sentence_first_only,
                            "Only first letter of field (ignore '.', '!', '?')",
                        );
                        ui.end_row();
                    }
                });
        }
        BatchAction::SimpleReplace {
            target,
            find,
            replace,
            case_sensitive,
            whole_words,
        } => {
            egui::Grid::new(format!("{id_prefix}_simple_replace_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    render_target_combo_rows(
                        ui,
                        s,
                        s.lbl_target_field,
                        &format!("{id_prefix}_repl_target"),
                        ctrl_w,
                        target,
                        custom_buf,
                    );
                    ui.label(s.lbl_find);
                    ui.add(egui::TextEdit::singleline(find).desired_width(ctrl_w));
                    ui.end_row();
                    ui.label(s.lbl_replace_with);
                    ui.add(egui::TextEdit::singleline(replace).desired_width(ctrl_w));
                    ui.end_row();
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.checkbox(case_sensitive, s.lbl_case_sensitive);
                        ui.checkbox(whole_words, s.lbl_whole_words);
                    });
                    ui.end_row();
                });
        }
        BatchAction::RegexReplace {
            target,
            pattern,
            replacement,
            case_insensitive,
            whole_words,
        } => {
            egui::Grid::new(format!("{id_prefix}_regex_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    render_target_combo_rows(
                        ui,
                        s,
                        s.lbl_target_field,
                        &format!("{id_prefix}_rx_target"),
                        ctrl_w,
                        target,
                        custom_buf,
                    );
                    ui.label(s.lbl_regex_pattern);
                    ui.add(
                        egui::TextEdit::singleline(pattern)
                            .desired_width(ctrl_w)
                            .hint_text(s.lbl_regex_hint),
                    );
                    ui.end_row();
                    ui.label(s.lbl_regex_replacement);
                    ui.add(egui::TextEdit::singleline(replacement).desired_width(ctrl_w));
                    ui.end_row();
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.checkbox(case_insensitive, s.lbl_regex_ci);
                        ui.checkbox(whole_words, "Whole words (\\b)");
                    });
                    ui.end_row();
                });
        }
        BatchAction::FormatAnyField {
            field_name,
            template,
            ..
        } => {
            egui::Grid::new(format!("{id_prefix}_fmt_any_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(s.lbl_target_field);
                    render_field_name_combo(
                        ui,
                        &format!("{id_prefix}_fmt_any_combo"),
                        ctrl_w,
                        field_name,
                        &["_FILENAME", "_DIRECTORY"],
                        true,
                        "TITLE, ARTIST, or custom",
                    );
                    ui.end_row();
                    ui.label(s.lbl_format_pattern);
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_fmt_any_pat"),
                        template,
                        ctrl_w,
                        &mut pat_ctx,
                    );
                    ui.end_row();
                });
        }
        BatchAction::GuessValues {
            source_template,
            target_pattern,
        } => {
            egui::Grid::new(format!("{id_prefix}_guess_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(s.lbl_guess_source);
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_guess_src"),
                        source_template,
                        ctrl_w,
                        &mut pat_ctx,
                    );
                    ui.end_row();
                    ui.label(s.lbl_guess_pattern);
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_guess_pat"),
                        target_pattern,
                        ctrl_w,
                        &mut pat_ctx,
                    );
                    ui.end_row();
                });
        }
        BatchAction::ConvertCodepage { target, codepage } => {
            egui::Grid::new(format!("{id_prefix}_cp_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    render_target_combo_rows(
                        ui,
                        s,
                        s.lbl_target_field,
                        &format!("{id_prefix}_cp_target"),
                        ctrl_w,
                        target,
                        custom_buf,
                    );
                    ui.label("Source encoding:");
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_cp_combo"))
                        .width(ctrl_w)
                        .selected_text(codepage.as_str())
                        .show_ui(ui, |ui| {
                            for &cp in SUPPORTED_CODEPAGES {
                                ui.selectable_value(codepage, cp.to_string(), cp);
                            }
                        });
                    ui.end_row();
                });
        }
        BatchAction::ImportTextFile {
            target_field,
            file_pattern,
        } => {
            egui::Grid::new(format!("{id_prefix}_import_text_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Target Field:");
                    render_field_name_combo(
                        ui,
                        &format!("{id_prefix}_import_text_field"),
                        ctrl_w,
                        target_field,
                        &["UNSYNCEDLYRICS", "COMMENT", "BIOGRAPHY", "NOTES", "DESCRIPTION"],
                        false,
                        "e.g. UNSYNCEDLYRICS",
                    );
                    ui.end_row();
                    ui.label("Text file path:");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let browse_w = 72.0;
                        render_pattern_input(
                            ui,
                            &format!("{id_prefix}_import_text_pat"),
                            file_pattern,
                            (ctrl_w - browse_w - 4.0).max(140.0),
                            &mut pat_ctx,
                        );
                        if ui.button("Browse...").clicked() {
                            event = Some(ActionEditorEvent::BrowseImportTextFile);
                        }
                    });
                    ui.end_row();
                });
        }
        BatchAction::SplitFieldBySeparator {
            field_name,
            separator,
        } => {
            render_cleanup_field_and_sep(ui, s, id_prefix, ctrl_w, field_name, separator);
        }
        BatchAction::MergeDuplicateFields {
            field_name,
            separator,
            remove_duplicates,
        } => {
            render_cleanup_field_and_sep(ui, s, id_prefix, ctrl_w, field_name, separator);
            ui.checkbox(remove_duplicates, "Remove duplicate values when merging");
        }
        BatchAction::RemoveDuplicateFields { field_name } => {
            let mut buf = field_name.clone().unwrap_or_default();
            egui::Grid::new(format!("{id_prefix}_dedupe_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Field name:");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut buf)
                                .desired_width(ctrl_w)
                                .hint_text("empty = all fields"),
                        )
                        .changed()
                    {
                        let t = buf.trim().to_ascii_uppercase();
                        *field_name = (!t.is_empty()).then_some(t);
                    }
                    ui.end_row();
                });
        }
        BatchAction::RemoveFields { fields } => {
            let mut csv = fields.join(", ");
            egui::Grid::new(format!("{id_prefix}_rm_fields_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(s.lbl_fields_csv);
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut csv)
                                .desired_width(ctrl_w)
                                .hint_text("e.g. COMMENT; PICTURE"),
                        )
                        .changed()
                    {
                        *fields = csv
                            .split([',', ';'])
                            .map(|x| x.trim().to_ascii_uppercase())
                            .filter(|x| !x.is_empty())
                            .collect();
                    }
                    ui.end_row();
                });
        }
        BatchAction::RemoveFieldsExcept { keep_fields } => {
            let mut csv = keep_fields.join(", ");
            egui::Grid::new(format!("{id_prefix}_keep_fields_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label(s.lbl_fields_csv);
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut csv)
                                .desired_width(ctrl_w)
                                .hint_text("e.g. ARTIST; TITLE; PICTURE"),
                        )
                        .changed()
                    {
                        *keep_fields = csv
                            .split([',', ';'])
                            .map(|x| x.trim().to_ascii_uppercase())
                            .filter(|x| !x.is_empty())
                            .collect();
                    }
                    ui.end_row();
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
            egui::Grid::new(format!("{id_prefix}_pl_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Playlist path:");
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_pl_tpl"),
                        template_path,
                        ctrl_w,
                        &mut pat_ctx,
                    );
                    ui.end_row();
                    ui.label("Format:");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(format!("{id_prefix}_pl_fmt"))
                            .selected_text(format.label())
                            .show_ui(ui, |ui| {
                                for fmt in
                                    [PlaylistFormat::M3u8, PlaylistFormat::M3u, PlaylistFormat::Pls]
                                {
                                    ui.selectable_value(format, fmt, fmt.label());
                                }
                            });
                        ui.checkbox(relative_paths, "Relative paths");
                        ui.checkbox(no_create_dirs, "No new dirs");
                    });
                    ui.end_row();
                    ui.label("Title format:");
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_pl_title"),
                        title_template,
                        ctrl_w,
                        &mut pat_ctx,
                    );
                    ui.end_row();
                    ui.label("Sort by:");
                    ui.add(
                        egui::TextEdit::singleline(sort_pattern)
                            .desired_width(ctrl_w)
                            .hint_text("e.g. %track%"),
                    );
                    ui.end_row();
                });
        }
        BatchAction::ExportStep {
            script,
            output_path_pattern,
            append,
            one_file_per_dir,
        } => {
            egui::Grid::new(format!("{id_prefix}_exp_grid"))
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    if !export_templates.is_empty() {
                        ui.label("Template:");
                        egui::ComboBox::from_id_salt(format!("{id_prefix}_exp_mte"))
                            .width(ctrl_w)
                            .selected_text("Load template...")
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
                        ui.end_row();
                    }
                    ui.label("Output file:");
                    ui.add(egui::TextEdit::singleline(output_path_pattern).desired_width(ctrl_w));
                    ui.end_row();
                    ui.label("");
                    ui.horizontal(|ui| {
                        ui.checkbox(append, "Append");
                        ui.checkbox(one_file_per_dir, "One file per dir");
                    });
                    ui.end_row();
                });
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::multiline(script)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
        }
        BatchAction::Cover(cov) => {
            render_cover_action_editor(ui, s, id_prefix, ctrl_w, cov, pat_ctx);
        }
    }
    event
}

fn render_cleanup_field_and_sep(
    ui: &mut egui::Ui,
    s: &Strings,
    id_prefix: &str,
    ctrl_w: f32,
    field_name: &mut String,
    separator: &mut String,
) {
    egui::Grid::new(format!("{id_prefix}_cleanup_grid"))
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label(s.dlg_ext_field_name);
            render_field_name_combo(
                ui,
                &format!("{id_prefix}_cleanup_field_combo"),
                ctrl_w,
                field_name,
                &["GENRE", "ARTIST", "ALBUMARTIST", "COMPOSER", "STYLE", "MOOD"],
                false,
                "e.g. GENRE",
            );
            ui.end_row();
            ui.label(s.lbl_separator);
            ui.add(egui::TextEdit::singleline(separator).desired_width(ctrl_w));
            ui.end_row();
        });
}
