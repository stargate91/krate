use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::core::actions::{BatchAction, CaseMode, FieldTarget};
use crate::core::model::FieldKey;
use crate::core::settings::{ColumnId, ThemeMode};

const EN_JSON: &str = include_str!("../../locales/en.json");
static EN_RAW: OnceLock<RawStrings> = OnceLock::new();
static EN_STRINGS: OnceLock<Strings> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Locale {
    #[default]
    En,
}

impl Locale {
    pub fn strings(self) -> &'static Strings {
        match self {
            Locale::En => EN_STRINGS.get_or_init(|| {
                let raw = EN_RAW.get_or_init(|| {
                    Self::validate_json(EN_JSON).expect("embedded locales/en.json must be valid")
                });
                Strings::from_raw(raw)
            }),
        }
    }

    pub fn validate_json(json: &str) -> Result<RawStrings, serde_json::Error> {
        serde_json::from_str(json)
    }
}

macro_rules! define_strings {
    ($($field:ident),* $(,)?) => {
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct RawStrings {
            $(pub $field: String,)*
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

    // Menus & Toolbar
    menu_file,
    menu_open_folder,
    menu_add_folder,
    menu_open_files,
    menu_add_files,
    menu_save_all,
    menu_save_selected,
    menu_id3v23,
    menu_strip_legacy,
    menu_preview_internal,
    menu_open_external,
    menu_quit,

    menu_edit,
    menu_undo,
    menu_redo,
    menu_select_all,
    menu_clear_selection,
    menu_revert_selected,
    menu_revert_all,

    menu_tools,
    menu_t2f,
    menu_f2t,
    menu_numbering,
    menu_batch,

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
    editor_cover_remove,
    editor_cover_export,
    editor_cover_revert,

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
    table_ctx_save_track,
    table_ctx_revert_track,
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

    // Confirm close dialog
    dlg_confirm_close_title,
    dlg_confirm_close_body_suffix,
    dlg_save_and_quit,
    dlg_discard_and_quit,

    // Pattern dialogs
    dlg_t2f_title,
    dlg_t2f_pattern_help,
    dlg_t2f_pad_track,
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
    tab_regex,
    tab_format,
    tab_groups,
    lbl_target_field,
    lbl_collapse_spaces,
    lbl_regex_pattern,
    lbl_regex_hint,
    lbl_regex_replacement,
    lbl_regex_ci,
    lbl_format_pattern,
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

    // MusicBrainz dialog
    dlg_mb_title,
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
    action_regex_prefix,
    action_format_prefix,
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

    pub fn field_target_label(&self, target: FieldTarget) -> &'static str {
        match target {
            FieldTarget::AllTextFields => self.target_all_text_fields,
            FieldTarget::Single(k) => self.field_label(k),
        }
    }

    pub fn describe_action(&self, action: &BatchAction) -> String {
        match action {
            BatchAction::ChangeCase { target, mode } => {
                format!(
                    "{} ({}): {}",
                    self.action_case_prefix,
                    self.field_target_label(*target),
                    self.case_mode_label(*mode)
                )
            }
            BatchAction::TrimWhitespace {
                target,
                collapse_inner,
            } => {
                if *collapse_inner {
                    format!(
                        "{} ({})",
                        self.action_trim_collapse,
                        self.field_target_label(*target)
                    )
                } else {
                    format!(
                        "{} ({})",
                        self.action_trim_edges,
                        self.field_target_label(*target)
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
                self.field_target_label(*target)
            ),
            BatchAction::FormatField {
                target, template, ..
            } => format!(
                "{} ({}): {template}",
                self.action_format_prefix,
                self.field_label(*target)
            ),
        }
    }
}
