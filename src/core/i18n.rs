use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::core::actions::{BatchAction, CaseMode, FieldTarget};
use crate::core::model::FieldKey;
use crate::core::settings::{ColumnId, ThemeMode};

const EN_JSON: &str = include_str!("../../locales/en.json");
const HU_JSON: &str = include_str!("../../locales/hu.json");
static EN_RAW: OnceLock<Box<RawStrings>> = OnceLock::new();
static EN_STRINGS: OnceLock<Strings> = OnceLock::new();
static HU_RAW: OnceLock<Box<RawStrings>> = OnceLock::new();
static HU_STRINGS: OnceLock<Strings> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Locale {
    #[default]
    En,
    Hu,
}

impl Locale {
    pub const ALL: [Locale; 2] = [Locale::En, Locale::Hu];

    pub fn label(self) -> &'static str {
        match self {
            Locale::En => "English",
            Locale::Hu => "Magyar",
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Locale::En => EN_STRINGS.get_or_init(|| {
                let raw = EN_RAW.get_or_init(|| {
                    Self::validate_json(EN_JSON).expect("embedded locales/en.json must be valid")
                });
                Strings::from_raw(raw)
            }),
            Locale::Hu => HU_STRINGS.get_or_init(|| {
                let raw = HU_RAW.get_or_init(|| {
                    Self::validate_json(HU_JSON).expect("embedded locales/hu.json must be valid")
                });
                Strings::from_raw(raw)
            }),
        }
    }

    pub fn validate_json(json: &str) -> Result<Box<RawStrings>, serde_json::Error> {
        let mut map: HashMap<String, String> = serde_json::from_str(json)?;
        RawStrings::from_map(&mut map)
    }
}

#[inline(never)]
fn validate_map_keys(
    map: &HashMap<String, String>,
    expected: &[&str],
) -> Result<(), serde_json::Error> {
    for &key in expected {
        if !map.contains_key(key) {
            return Err(<serde_json::Error as serde::de::Error>::custom(format!(
                "missing i18n key: {key}"
            )));
        }
    }
    for key in map.keys() {
        if !expected.contains(&key.as_str()) {
            return Err(<serde_json::Error as serde::de::Error>::custom(format!(
                "unknown i18n key: {key}"
            )));
        }
    }
    Ok(())
}

#[inline(never)]
fn fill_key(dst: &mut String, map: &mut HashMap<String, String>, key: &str) {
    if let Some(v) = map.remove(key) {
        *dst = v;
    }
}

macro_rules! define_strings {
    ($($field:ident),* $(,)?) => {
        #[derive(Debug)]
        pub struct RawStrings {
            $(pub $field: String,)*
        }

        const EXPECTED_KEYS: &[&str] = &[$(stringify!($field),)*];

        impl RawStrings {
            fn from_map(map: &mut HashMap<String, String>) -> Result<Box<Self>, serde_json::Error> {
                validate_map_keys(map, EXPECTED_KEYS)?;
                let mut raw = Box::new(Self {
                    $($field: String::new(),)*
                });
                $(fill_key(&mut raw.$field, map, stringify!($field));)*
                Ok(raw)
            }
        }

        pub struct Strings {
            $(pub $field: &'static str,)*
        }

        impl Strings {
            fn from_raw(raw: &'static RawStrings) -> Self {
                Self {
                    $($field: raw.$field.as_str(),)*
                }
            }
        }
    };
}

define_strings!(
    // App & status
    ready_hint,
    dnd_overlay,
    no_modified_to_save,
    saving_progress_suffix,
    reverted_selected_suffix,
    reverted_all_prefix,
    reverted_all_suffix,
    cover_set_prefix,
    cover_marked_removed,
    cover_none_to_export,
    cover_saved_prefix,
    cover_export_err_prefix,
    previewing_prefix,
    open_player_err_prefix,
    opened_player_prefix,
    undone_prefix,
    redone_prefix,
    scan_starting_suffix,
    scan_cancelled_fmt_prefix,
    scan_done_errors_prefix,
    scan_done_prefix,
    save_done_ok_suffix,
    save_done_err_mid,
    rename_done_ok_suffix,
    rename_done_err_mid,

    // History labels
    hist_revert_selected,
    hist_revert_all,
    hist_cover_replace,
    hist_cover_remove,
    hist_cover_revert,
    hist_revert_track,
    hist_edit_suffix,
    hist_revert_suffix,
    hist_f2t,
    hist_numbering,
    hist_batch,
    hist_action_group_prefix,
    hist_musicbrainz,
    hist_rename,
    hist_extended_tags,
    hist_t2t,
    hist_text_to_tag,
    hist_strip_tags,
    hist_online_tag,
    hist_cut_tags,
    hist_paste_tags,

    // Menus & Toolbar
    menu_file,
    menu_open_folder,
    menu_add_folder,
    menu_open_files,
    menu_add_files,
    menu_save_all,
    menu_save_selected,
    menu_export,
    menu_refresh,
    menu_options,
    menu_id3v23,
    menu_strip_legacy,
    menu_preview_internal,
    menu_open_external,
    menu_quit,

    menu_edit,
    menu_undo,
    menu_redo,
    menu_copy_tags,
    menu_cut_tags,
    menu_paste_tags,
    menu_select_all,
    menu_clear_selection,
    menu_revert_selected,
    menu_revert_all,
    menu_extended_tags,

    menu_tools,
    menu_t2f,
    menu_f2t,
    menu_f2f,
    menu_text_to_tag,
    menu_t2t,
    menu_numbering,
    menu_batch,
    menu_strip_all_tags,

    menu_online,
    menu_musicbrainz,

    menu_view,
    menu_columns,
    menu_scan_errors,
    menu_theme,

    btn_folder,
    tip_open_folder,
    btn_files,
    tip_add_files,
    btn_save,
    tip_save,
    btn_revert,
    tip_revert,
    btn_t2f,
    btn_f2t,
    btn_numbering,
    btn_batch,
    btn_musicbrainz,
    btn_extended_tags,
    btn_export,
    btn_refresh,
    btn_preview,
    tip_preview,
    tip_theme,
    btn_columns,

    // Status bar
    status_tracks,
    status_selected,
    status_modified,
    status_errors,
    status_scanning,
    status_saving,
    btn_cancel,
    tip_volume,
    tip_stop,
    tip_pause_resume,

    // Editor panel
    editor_title,
    editor_empty,
    editor_single,
    editor_files_word,
    editor_keep_hint,
    editor_cover_title,
    editor_modified_field,
    editor_revert_field,
    editor_clear_field,
    editor_cover_loading,
    editor_cover_mixed,
    editor_cover_none,
    editor_cover_unknown_dims,
    editor_cover_dirty,
    editor_cover_replace,
    editor_cover_add,
    editor_cover_remove,
    editor_cover_export,
    editor_cover_revert,
    editor_cover_copy,
    editor_cover_paste,
    editor_cover_kind,
    editor_extended_btn,

    // Table panel
    table_filter_label,
    table_filter_hint,
    table_filter_tooltip,
    table_clear_filter,
    table_modified_only,
    table_matches_word,
    table_empty_heading,
    table_empty_body,
    table_open_folder,
    table_all_cols_hidden,
    table_ctx_preview,
    table_ctx_external,
    table_ctx_open_folder,
    table_ctx_edit_inline,
    table_ctx_extended,
    table_ctx_save_track,
    table_ctx_revert_track,
    table_ctx_copy_to,
    table_ctx_move_to,
    table_ctx_strip_tags,
    table_ctx_delete_file,
    table_ctx_copy_tags,
    table_ctx_cut_tags,
    table_ctx_paste_tags,
    table_diff_modified_hdr,
    table_diff_generic,
    table_diff_cover,
    table_diff_original,

    // Dialogs common
    btn_close,
    btn_apply,
    col_filename,
    col_old,
    col_new,

    // Confirm close & delete dialogs
    dlg_confirm_close_title,
    dlg_confirm_close_body_suffix,
    dlg_save_and_quit,
    dlg_discard_and_quit,
    dlg_confirm_delete_title,
    dlg_confirm_delete_body,
    dlg_delete_confirm_btn,

    // Pattern & converter dialogs
    dlg_t2f_title,
    dlg_t2f_pattern_help,
    dlg_t2f_pad_track,
    dlg_t2f_prune_dirs,
    dlg_presets,
    dlg_t2f_old_name,
    dlg_t2f_new_name,
    dlg_t2f_rename_btn,
    dlg_t2f_fix_collisions,
    dlg_f2t_title,
    dlg_f2t_pattern_help,
    dlg_f2t_extracted,
    dlg_f2t_no_match,
    dlg_f2t_apply_btn,
    dlg_f2f_title,
    dlg_f2f_from_lbl,
    dlg_f2f_to_lbl,
    dlg_text2tag_title,
    dlg_text2tag_load_btn,
    dlg_text2tag_paste_hint,
    dlg_text2tag_pattern_lbl,
    dlg_t2t_title,
    dlg_t2t_target_lbl,
    dlg_t2t_pattern_lbl,

    // Extended tags dialog
    dlg_ext_title,
    dlg_ext_fields_tab,
    dlg_ext_lyrics_tab,
    dlg_ext_add_field,
    dlg_ext_field_name,
    dlg_ext_field_value,
    dlg_ext_multi_hint,
    dlg_ext_remove_field,
    dlg_ext_btn_add,

    // Export & Playlist dialog
    dlg_export_title,
    tab_playlist,
    tab_metadata_export,
    lbl_playlist_format,
    lbl_relative_paths,
    lbl_title_template,
    lbl_export_format,
    lbl_custom_header,
    lbl_custom_row,
    lbl_custom_footer,
    btn_save_file,
    lbl_preview_output,

    // Track numbering dialog
    dlg_num_title,
    dlg_num_start,
    dlg_num_pad,
    dlg_num_save_total,
    dlg_num_reset_folder,
    dlg_num_reset_disc,

    // Batch actions dialog
    dlg_batch_title,
    tab_case,
    tab_trim,
    tab_replace,
    tab_regex,
    tab_format,
    tab_guess,
    tab_cleanup,
    tab_cover_actions,
    tab_groups,
    lbl_target_field,
    lbl_collapse_spaces,
    lbl_find,
    lbl_replace_with,
    lbl_case_sensitive,
    lbl_whole_words,
    lbl_regex_pattern,
    lbl_regex_hint,
    lbl_regex_replacement,
    lbl_regex_ci,
    lbl_format_pattern,
    lbl_guess_source,
    lbl_guess_pattern,
    lbl_cleanup_op,
    lbl_separator,
    lbl_fields_csv,
    btn_strip_all_tags,
    lbl_cover_op,
    lbl_cover_file_pattern,
    lbl_cover_max_dim,
    lbl_cover_to_jpeg,
    lbl_cover_quality,
    btn_run_cover_action,
    lbl_examples,
    col_file,
    col_field,
    btn_add_to_chain,
    tip_add_to_chain,
    grp_saved_chains,
    grp_run,
    grp_delete,
    grp_defaults,
    grp_steps_builder,
    grp_selected_steps,
    grp_draft_steps,
    grp_new_name_hint,
    grp_save_btn,

    // Online tag sources dialog
    dlg_mb_title,
    lbl_provider,
    lbl_discogs_token,
    lbl_artist,
    lbl_album_barcode,
    hint_album_barcode,
    lbl_fetch_cover,
    btn_search,
    lbl_mb_loading,
    lbl_mb_results,
    lbl_mb_matching,
    lbl_mb_embed_cover,
    lbl_mb_no_cover,
    lbl_mb_offset,
    btn_mb_auto_align,
    tip_mb_auto_align,
    lbl_mb_unmatched_track,
    lbl_mb_select_release,
    lbl_import_fields,

    // Columns & Scan Errors dialogs
    dlg_cols_title,
    btn_reset_defaults,
    dlg_scan_err_title,
    lbl_scan_err_suffix,
    col_path,
    col_error,
    btn_clear_log,

    // Field labels
    field_title,
    field_artist,
    field_album,
    field_album_artist,
    field_composer,
    field_year,
    field_track,
    field_track_total,
    field_disc,
    field_disc_total,
    field_genre,
    field_comment,

    // Column labels
    column_dirty,
    column_filename,
    column_title,
    column_artist,
    column_album,
    column_album_artist,
    column_composer,
    column_year,
    column_track,
    column_genre,
    column_duration,
    column_bitrate,
    column_format,
    column_tag_types,

    // Theme & Case & Target labels
    theme_dark,
    theme_light,
    theme_system,
    case_title,
    case_upper,
    case_lower,
    case_sentence,
    target_all_text_fields,
    action_case_prefix,
    action_trim_collapse,
    action_trim_edges,
    action_replace_prefix,
    action_regex_prefix,
    action_format_prefix,
    action_guess_prefix,
    action_split_prefix,
    action_merge_prefix,
    action_dedupe_prefix,
    action_remove_fields_prefix,
    action_keep_fields_prefix,
);

impl Strings {
    pub fn field_label(&self, key: FieldKey) -> &'static str {
        match key {
            FieldKey::Title => self.field_title,
            FieldKey::Artist => self.field_artist,
            FieldKey::Album => self.field_album,
            FieldKey::AlbumArtist => self.field_album_artist,
            FieldKey::Composer => self.field_composer,
            FieldKey::Year => self.field_year,
            FieldKey::Track => self.field_track,
            FieldKey::TrackTotal => self.field_track_total,
            FieldKey::Disc => self.field_disc,
            FieldKey::DiscTotal => self.field_disc_total,
            FieldKey::Genre => self.field_genre,
            FieldKey::Comment => self.field_comment,
        }
    }

    pub fn column_label(&self, col: ColumnId) -> &'static str {
        match col {
            ColumnId::Dirty => self.column_dirty,
            ColumnId::FileName => self.column_filename,
            ColumnId::Title => self.column_title,
            ColumnId::Artist => self.column_artist,
            ColumnId::Album => self.column_album,
            ColumnId::AlbumArtist => self.column_album_artist,
            ColumnId::Composer => self.column_composer,
            ColumnId::Year => self.column_year,
            ColumnId::Track => self.column_track,
            ColumnId::Genre => self.column_genre,
            ColumnId::Duration => self.column_duration,
            ColumnId::Bitrate => self.column_bitrate,
            ColumnId::Format => self.column_format,
            ColumnId::TagTypes => self.column_tag_types,
        }
    }

    pub fn theme_label(&self, mode: ThemeMode) -> &'static str {
        match mode {
            ThemeMode::Dark => self.theme_dark,
            ThemeMode::Light => self.theme_light,
            ThemeMode::System => self.theme_system,
        }
    }

    pub fn case_mode_label(&self, mode: CaseMode) -> &'static str {
        match mode {
            CaseMode::TitleCase => self.case_title,
            CaseMode::Upper => self.case_upper,
            CaseMode::Lower => self.case_lower,
            CaseMode::SentenceCase => self.case_sentence,
        }
    }

    pub fn field_target_label(&self, target: &FieldTarget) -> String {
        match target {
            FieldTarget::AllTextFields => format!("_TAG ({})", self.target_all_text_fields),
            FieldTarget::AllWithFilename => "_ALL (Tags + Filename)".to_string(),
            FieldTarget::Filename => "_FILENAME".to_string(),
            FieldTarget::Single(k) => self.field_label(*k).to_string(),
            FieldTarget::Custom(name) => name.clone(),
        }
    }

    pub fn describe_action(&self, action: &BatchAction) -> String {
        match action {
            BatchAction::ChangeCase { target, mode } => {
                format!(
                    "{} ({}): {}",
                    self.action_case_prefix,
                    self.field_target_label(target),
                    self.case_mode_label(*mode)
                )
            }
            BatchAction::ChangeCaseCustom {
                target,
                mode,
                word_delimiters,
                ..
            } => {
                if word_delimiters.is_empty() {
                    format!(
                        "{} ({}): {}",
                        self.action_case_prefix,
                        self.field_target_label(target),
                        self.case_mode_label(*mode)
                    )
                } else {
                    format!(
                        "{} ({}): {} [{word_delimiters}]",
                        self.action_case_prefix,
                        self.field_target_label(target),
                        self.case_mode_label(*mode)
                    )
                }
            }
            BatchAction::TrimWhitespace {
                target,
                collapse_inner,
            } => {
                if *collapse_inner {
                    format!(
                        "{} ({})",
                        self.action_trim_collapse,
                        self.field_target_label(target)
                    )
                } else {
                    format!(
                        "{} ({})",
                        self.action_trim_edges,
                        self.field_target_label(target)
                    )
                }
            }
            BatchAction::RegexReplace {
                target,
                pattern,
                replacement,
                ..
            } => format!(
                "{} ({}): /{pattern}/ -> \"{replacement}\"",
                self.action_regex_prefix,
                self.field_target_label(target)
            ),
            BatchAction::FormatField {
                target, template, ..
            } => format!(
                "{} ({}): {template}",
                self.action_format_prefix,
                self.field_label(*target)
            ),
            BatchAction::FormatAnyField {
                field_name,
                template,
                ..
            } => format!("{} ({field_name}): {template}", self.action_format_prefix),
            BatchAction::SimpleReplace {
                target,
                find,
                replace,
                ..
            } => format!(
                "{} ({}): \"{find}\" -> \"{replace}\"",
                self.action_replace_prefix,
                self.field_target_label(target)
            ),
            BatchAction::GuessValues {
                source_template,
                target_pattern,
            } => format!(
                "{}: {source_template} -> {target_pattern}",
                self.action_guess_prefix
            ),
            BatchAction::ConvertCodepage { target, codepage } => format!(
                "Codepage ({}): {codepage}",
                self.field_target_label(target)
            ),
            BatchAction::ImportTextFile {
                target_field,
                file_pattern,
            } => format!("Import Text ({target_field}): {file_pattern}"),
            BatchAction::GeneratePlaylistStep { template_path, .. } => {
                format!("Playlist Step: {template_path}")
            }
            BatchAction::ExportStep { output_path_pattern, .. } => {
                format!("Export Step: {output_path_pattern}")
            }
            BatchAction::Cover(c) => BatchAction::Cover(c.clone()).describe(),
            BatchAction::SplitFieldBySeparator {
                field_name,
                separator,
            } => format!(
                "{} ({field_name}): \"{separator}\"",
                self.action_split_prefix
            ),
            BatchAction::MergeDuplicateFields {
                field_name,
                separator,
                ..
            } => format!(
                "{} ({field_name}): \"{separator}\"",
                self.action_merge_prefix
            ),
            BatchAction::RemoveDuplicateFields { field_name } => format!(
                "{} ({})",
                self.action_dedupe_prefix,
                field_name.as_deref().unwrap_or("*")
            ),
            BatchAction::RemoveFields { fields } => format!(
                "{}: {}",
                self.action_remove_fields_prefix,
                fields.join(", ")
            ),
            BatchAction::RemoveFieldsExcept { keep_fields } => format!(
                "{}: {}",
                self.action_keep_fields_prefix,
                keep_fields.join(", ")
            ),
        }
    }
}
