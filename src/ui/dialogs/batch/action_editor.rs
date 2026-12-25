use eframe::egui;

use crate::core::actions::{
    BatchAction, CaseMode, CoverBatchAction, CoverExportOverwrite, FieldTarget, SUPPORTED_CODEPAGES,
};
use crate::core::cover_ops::CoverTargetFormat;
use crate::core::export::{PlaylistFormat, strip_filename_directive};
use crate::core::i18n::Strings;
use crate::core::model::{CoverKind, FieldKey};
use crate::ui::dialogs::format_string_field;

pub(super) struct PatternFieldCtx<'a> {
    pub history: &'a [String],
    pub favorites: &'a mut Vec<String>,
}

fn render_pattern_input(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    width: f32,
    pat_ctx: &mut Option<PatternFieldCtx<'_>>,
) {
    if let Some(ctx) = pat_ctx.as_mut() {
        format_string_field(ui, id_salt, value, width, ctx.history, ctx.favorites);
    } else {
        ui.add(egui::TextEdit::singleline(value).desired_width(width));
    }
}

pub(super) fn render_target_combo_id(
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

fn render_case_editor(
    ui: &mut egui::Ui,
    s: &Strings,
    id_prefix: &str,
    target: &mut FieldTarget,
    mode: &mut CaseMode,
    word_delimiters: &mut String,
    preserve_uppercase: &mut bool,
    sentence_first_only: &mut bool,
    custom_buf: &mut String,
    show_custom_options: bool,
) {
    render_target_combo_id(
        ui,
        s,
        s.lbl_target_field,
        &format!("{id_prefix}_case_target"),
        target,
        custom_buf,
    );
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
    if show_custom_options {
        if *mode == CaseMode::TitleCase {
            ui.horizontal_wrapped(|ui| {
                ui.label("Word delimiters (blank = default):");
                ui.add(
                    egui::TextEdit::singleline(word_delimiters)
                        .desired_width(140.0)
                        .hint_text("e.g. ([/-."),
                );
                ui.checkbox(preserve_uppercase, "Preserve UPPERCASE ($caps2)");
            });
        } else if *mode == CaseMode::SentenceCase {
            ui.checkbox(
                sentence_first_only,
                "Only first letter of field (ignore '.', '!', '?')",
            );
        }
    }
}

pub(super) fn render_cover_action_editor(
    ui: &mut egui::Ui,
    s: &Strings,
    id_prefix: &str,
    cov: &mut CoverBatchAction,
    mut pat_ctx: Option<PatternFieldCtx<'_>>,
) {
    match cov {
        CoverBatchAction::ImportFromFile {
            pattern,
            pic_type,
            delete_existing,
        } => {
            ui.horizontal(|ui| {
                ui.label(s.lbl_cover_file_pattern);
                render_pattern_input(
                    ui,
                    &format!("{id_prefix}_cov_imp_pat"),
                    pattern,
                    240.0,
                    &mut pat_ctx,
                );
            });
            ui.horizontal(|ui| {
                ui.label(s.editor_cover_kind);
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_imp_kind"))
                    .selected_text(pic_type.label())
                    .show_ui(ui, |ui| {
                        for kind in CoverKind::ALL {
                            ui.selectable_value(pic_type, kind, kind.label());
                        }
                    });
                ui.checkbox(delete_existing, "Delete existing cover art before importing");
            });
        }
        CoverBatchAction::SetCoverProperties {
            pic_type,
            description,
            update_type,
            filter_kind,
        } => {
            ui.horizontal(|ui| {
                ui.checkbox(update_type, s.editor_cover_kind);
                if *update_type {
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_prop_kind"))
                        .selected_text(pic_type.label())
                        .show_ui(ui, |ui| {
                            for kind in CoverKind::ALL {
                                ui.selectable_value(pic_type, kind, kind.label());
                            }
                        });
                }
                ui.label("Only source type:");
                let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_prop_fk"))
                    .selected_text(fk_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(filter_kind, None, "Any");
                        for kind in CoverKind::ALL {
                            ui.selectable_value(filter_kind, Some(kind), kind.label());
                        }
                    });
            });
            let mut has_desc = description.is_some();
            let mut desc_buf = description.clone().unwrap_or_default();
            ui.horizontal(|ui| {
                if ui.checkbox(&mut has_desc, "Set description:").changed() {
                    *description = has_desc.then_some(desc_buf.clone());
                }
                if has_desc {
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_cov_prop_desc"),
                        &mut desc_buf,
                        250.0,
                        &mut pat_ctx,
                    );
                    *description = Some(desc_buf);
                }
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
                ui.label(s.lbl_cover_file_pattern);
                render_pattern_input(
                    ui,
                    &format!("{id_prefix}_cov_exp_pat"),
                    pattern,
                    240.0,
                    &mut pat_ctx,
                );
            });
            ui.horizontal(|ui| {
                ui.label("Filter cover type:");
                let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_exp_fk"))
                    .selected_text(fk_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(filter_kind, None, "Any");
                        for kind in CoverKind::ALL {
                            ui.selectable_value(filter_kind, Some(kind), kind.label());
                        }
                    });
                ui.checkbox(export_all, "Export all embedded covers");
            });
            ui.horizontal(|ui| {
                ui.label("If file exists:");
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_exp_ow"))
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
                ui.checkbox(skip_duplicates, "Do not export duplicate covers");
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
                ui.label(s.lbl_cover_max_dim);
                if ui
                    .add(egui::DragValue::new(&mut dim_val).range(0..=4096))
                    .changed()
                {
                    *max_dim = (dim_val > 0).then_some(dim_val);
                }
                ui.label("Max KB (0 = unlimited):");
                if ui
                    .add(egui::DragValue::new(&mut kb_val).range(0..=20480))
                    .changed()
                {
                    *max_size_kb = (kb_val > 0).then_some(kb_val);
                }
            });
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_adj_fmt"))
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
                ui.label(s.lbl_cover_quality);
                ui.add(egui::DragValue::new(quality).range(10..=100));
                ui.label("Filter cover type:");
                let fk_lbl = filter_kind.map(|k| k.label()).unwrap_or("Any");
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cov_adj_fk"))
                    .selected_text(fk_lbl)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(filter_kind, None, "Any");
                        for kind in CoverKind::ALL {
                            ui.selectable_value(filter_kind, Some(kind), kind.label());
                        }
                    });
            });
        }
    }
}

pub(super) fn render_batch_action_editor(
    ui: &mut egui::Ui,
    s: &Strings,
    id_prefix: &str,
    act: &mut BatchAction,
    custom_buf: &mut String,
    export_templates: &[(String, String)],
    mut pat_ctx: Option<PatternFieldCtx<'_>>,
) {
    match act {
        BatchAction::ChangeCase { target, mode } => {
            let mut dummy_delims = String::new();
            let mut dummy_pres = false;
            let mut dummy_first = false;
            render_case_editor(
                ui,
                s,
                id_prefix,
                target,
                mode,
                &mut dummy_delims,
                &mut dummy_pres,
                &mut dummy_first,
                custom_buf,
                false,
            );
        }
        BatchAction::ChangeCaseCustom {
            target,
            mode,
            word_delimiters,
            preserve_uppercase,
            sentence_first_only,
        } => {
            render_case_editor(
                ui,
                s,
                id_prefix,
                target,
                mode,
                word_delimiters,
                preserve_uppercase,
                sentence_first_only,
                custom_buf,
                true,
            );
        }
        BatchAction::TrimWhitespace {
            target,
            collapse_inner,
        } => {
            render_target_combo_id(
                ui,
                s,
                s.lbl_target_field,
                &format!("{id_prefix}_trim_target"),
                target,
                custom_buf,
            );
            ui.checkbox(collapse_inner, s.lbl_collapse_spaces);
        }
        BatchAction::SimpleReplace {
            target,
            find,
            replace,
            case_sensitive,
            whole_words,
        } => {
            render_target_combo_id(
                ui,
                s,
                s.lbl_target_field,
                &format!("{id_prefix}_repl_target"),
                target,
                custom_buf,
            );
            egui::Grid::new(format!("{id_prefix}_simple_replace_inputs"))
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(s.lbl_find);
                    ui.add(egui::TextEdit::singleline(find).desired_width(300.0));
                    ui.end_row();
                    ui.label(s.lbl_replace_with);
                    ui.add(egui::TextEdit::singleline(replace).desired_width(300.0));
                    ui.end_row();
                });
            ui.horizontal(|ui| {
                ui.checkbox(case_sensitive, s.lbl_case_sensitive);
                ui.checkbox(whole_words, s.lbl_whole_words);
            });
        }
        BatchAction::RegexReplace {
            target,
            pattern,
            replacement,
            case_insensitive,
            whole_words,
        } => {
            render_target_combo_id(
                ui,
                s,
                s.lbl_target_field,
                &format!("{id_prefix}_rx_target"),
                target,
                custom_buf,
            );
            egui::Grid::new(format!("{id_prefix}_regex_inputs"))
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(s.lbl_regex_pattern);
                    ui.add(
                        egui::TextEdit::singleline(pattern)
                            .desired_width(300.0)
                            .hint_text(s.lbl_regex_hint),
                    );
                    ui.end_row();
                    ui.label(s.lbl_regex_replacement);
                    ui.add(egui::TextEdit::singleline(replacement).desired_width(300.0));
                    ui.end_row();
                });
            ui.horizontal(|ui| {
                ui.checkbox(case_insensitive, s.lbl_regex_ci);
                ui.checkbox(whole_words, "Whole words (\\b)");
            });
        }
        BatchAction::FormatField {
            target,
            template,
            pad_track,
        } => {
            ui.horizontal(|ui| {
                ui.label(s.lbl_target_field);
                egui::ComboBox::from_id_salt(format!("{id_prefix}_fmt_field_combo"))
                    .selected_text(target.canonical_name())
                    .show_ui(ui, |ui| {
                        for k in FieldKey::ALL {
                            ui.selectable_value(target, k, s.field_label(k));
                        }
                    });
                ui.checkbox(pad_track, "Pad track");
            });
            ui.horizontal(|ui| {
                ui.label(s.lbl_format_pattern);
                render_pattern_input(
                    ui,
                    &format!("{id_prefix}_fmt_pat"),
                    template,
                    300.0,
                    &mut pat_ctx,
                );
            });
        }
        BatchAction::FormatAnyField {
            field_name,
            template,
            ..
        } => {
            ui.horizontal(|ui| {
                ui.label(s.lbl_target_field);
                egui::ComboBox::from_id_salt(format!("{id_prefix}_fmt_any_combo"))
                    .width(130.0)
                    .selected_text(field_name.as_str())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(field_name, "_FILENAME".to_string(), "_FILENAME");
                        ui.selectable_value(field_name, "_DIRECTORY".to_string(), "_DIRECTORY");
                        for k in FieldKey::ALL {
                            let canon = k.canonical_name().to_string();
                            ui.selectable_value(field_name, canon, s.field_label(k));
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(field_name)
                        .desired_width(140.0)
                        .hint_text("or custom field"),
                );
            });
            ui.horizontal(|ui| {
                ui.label(s.lbl_format_pattern);
                render_pattern_input(
                    ui,
                    &format!("{id_prefix}_fmt_any_pat"),
                    template,
                    300.0,
                    &mut pat_ctx,
                );
            });
        }
        BatchAction::GuessValues {
            source_template,
            target_pattern,
        } => {
            egui::Grid::new(format!("{id_prefix}_guess_inputs"))
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(s.lbl_guess_source);
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_guess_src"),
                        source_template,
                        300.0,
                        &mut pat_ctx,
                    );
                    ui.end_row();
                    ui.label(s.lbl_guess_pattern);
                    render_pattern_input(
                        ui,
                        &format!("{id_prefix}_guess_pat"),
                        target_pattern,
                        300.0,
                        &mut pat_ctx,
                    );
                    ui.end_row();
                });
        }
        BatchAction::ConvertCodepage { target, codepage } => {
            render_target_combo_id(
                ui,
                s,
                s.lbl_target_field,
                &format!("{id_prefix}_cp_target"),
                target,
                custom_buf,
            );
            ui.horizontal(|ui| {
                ui.label("Source encoding (mojibake -> UTF-8):");
                egui::ComboBox::from_id_salt(format!("{id_prefix}_cp_combo"))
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
            egui::Grid::new(format!("{id_prefix}_import_text_inputs"))
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label("Target Field:");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(format!("{id_prefix}_import_text_field"))
                            .width(130.0)
                            .selected_text(target_field.as_str())
                            .show_ui(ui, |ui| {
                                for name in [
                                    "UNSYNCEDLYRICS",
                                    "COMMENT",
                                    "BIOGRAPHY",
                                    "NOTES",
                                    "DESCRIPTION",
                                ] {
                                    ui.selectable_value(target_field, name.to_string(), name);
                                }
                            });
                        ui.add(
                            egui::TextEdit::singleline(target_field)
                                .desired_width(140.0)
                                .hint_text("e.g. UNSYNCEDLYRICS"),
                        );
                    });
                    ui.end_row();
                    ui.label("Text file path/pattern:");
                    ui.horizontal(|ui| {
                        render_pattern_input(
                            ui,
                            &format!("{id_prefix}_import_text_pat"),
                            file_pattern,
                            240.0,
                            &mut pat_ctx,
                        );
                        if ui.small_button("Browse...").clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .add_filter("Text / Lyrics", &["txt", "lrc", "nfo", "csv"])
                                .pick_file()
                        {
                            *file_pattern = path.display().to_string();
                        }
                    });
                    ui.end_row();
                });
        }
        BatchAction::SplitFieldBySeparator {
            field_name,
            separator,
        } => {
            render_cleanup_field_and_sep(ui, s, id_prefix, field_name, separator);
        }
        BatchAction::MergeDuplicateFields {
            field_name,
            separator,
            remove_duplicates,
        } => {
            render_cleanup_field_and_sep(ui, s, id_prefix, field_name, separator);
            ui.checkbox(remove_duplicates, "Remove duplicate values when merging");
        }
        BatchAction::RemoveDuplicateFields { field_name } => {
            let mut buf = field_name.clone().unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label("Field name (empty = all):");
                if ui
                    .add(egui::TextEdit::singleline(&mut buf).desired_width(160.0))
                    .changed()
                {
                    let t = buf.trim().to_ascii_uppercase();
                    *field_name = (!t.is_empty()).then_some(t);
                }
            });
        }
        BatchAction::RemoveFields { fields } => {
            let mut csv = fields.join(", ");
            ui.horizontal(|ui| {
                ui.label(s.lbl_fields_csv);
                if ui
                    .add(egui::TextEdit::singleline(&mut csv).desired_width(280.0))
                    .changed()
                {
                    *fields = csv
                        .split(',')
                        .map(|x| x.trim().to_ascii_uppercase())
                        .filter(|x| !x.is_empty())
                        .collect();
                }
            });
            ui.label(
                egui::RichText::new("Tip: include PICTURE to remove embedded cover art.")
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
        }
        BatchAction::RemoveFieldsExcept { keep_fields } => {
            let mut csv = keep_fields.join(", ");
            ui.horizontal(|ui| {
                ui.label(s.lbl_fields_csv);
                if ui
                    .add(egui::TextEdit::singleline(&mut csv).desired_width(280.0))
                    .changed()
                {
                    *keep_fields = csv
                        .split(',')
                        .map(|x| x.trim().to_ascii_uppercase())
                        .filter(|x| !x.is_empty())
                        .collect();
                }
            });
            ui.label(
                egui::RichText::new("Tip: include PICTURE to keep embedded cover art.")
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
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
                ui.label("Playlist path/name:");
                render_pattern_input(
                    ui,
                    &format!("{id_prefix}_pl_tpl"),
                    template_path,
                    210.0,
                    &mut pat_ctx,
                );
                egui::ComboBox::from_id_salt(format!("{id_prefix}_pl_fmt"))
                    .selected_text(format.label())
                    .show_ui(ui, |ui| {
                        for fmt in [PlaylistFormat::M3u8, PlaylistFormat::M3u, PlaylistFormat::Pls] {
                            ui.selectable_value(format, fmt, fmt.label());
                        }
                    });
                ui.checkbox(relative_paths, "Relative");
            });
            ui.horizontal(|ui| {
                ui.label("Title format:");
                render_pattern_input(
                    ui,
                    &format!("{id_prefix}_pl_title"),
                    title_template,
                    180.0,
                    &mut pat_ctx,
                );
                ui.label("Sort by:");
                ui.add(
                    egui::TextEdit::singleline(sort_pattern)
                        .desired_width(120.0)
                        .hint_text("e.g. %track%"),
                );
            });
            ui.checkbox(no_create_dirs, "Do not create missing directories");
        }
        BatchAction::ExportStep {
            script,
            output_path_pattern,
            append,
            one_file_per_dir,
        } => {
            ui.horizontal(|ui| {
                if !export_templates.is_empty() {
                    ui.label("Preset (.mte):");
                    egui::ComboBox::from_id_salt(format!("{id_prefix}_exp_mte"))
                        .selected_text("Load .mte template...")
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
                ui.label("Output:");
                ui.add(egui::TextEdit::singleline(output_path_pattern).desired_width(180.0));
                ui.checkbox(append, "Append");
                ui.checkbox(one_file_per_dir, "One file per dir");
            });
            ui.add(
                egui::TextEdit::multiline(script)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
        }
        BatchAction::Cover(cov) => {
            render_cover_action_editor(ui, s, id_prefix, cov, pat_ctx);
        }
    }
}

fn render_cleanup_field_and_sep(
    ui: &mut egui::Ui,
    s: &Strings,
    id_prefix: &str,
    field_name: &mut String,
    separator: &mut String,
) {
    ui.horizontal(|ui| {
        ui.label(s.dlg_ext_field_name);
        egui::ComboBox::from_id_salt(format!("{id_prefix}_cleanup_field_combo"))
            .width(120.0)
            .selected_text(field_name.as_str())
            .show_ui(ui, |ui| {
                for f in ["GENRE", "ARTIST", "ALBUMARTIST", "COMPOSER", "STYLE", "MOOD"] {
                    ui.selectable_value(field_name, f.to_string(), f);
                }
            });
        ui.add(egui::TextEdit::singleline(field_name).desired_width(120.0));
        ui.label(s.lbl_separator);
        ui.add(egui::TextEdit::singleline(separator).desired_width(80.0));
    });
}
