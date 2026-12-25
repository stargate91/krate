pub mod dialogs;
pub mod editor;
pub mod icons;
pub mod status;
pub mod table;
pub mod toolbar;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;

use crate::core::actions::{
    ActionGroup, BatchAction, CaseMode, CoverBatchAction, CoverExportOverwrite, FieldTarget,
    NumberingOptions, apply_action_group, apply_batch_action, collect_directory_renames,
    collect_filename_renames,
};
use crate::core::bandcamp::BandcampSearchOptions;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::export::{
    ExportFormat, PlaylistFormat, PlaylistOptions, generate_playlists_per_folder,
    load_export_templates, parse_cue_sheet, parse_playlist_or_cue_paths,
};
use crate::core::filter::{
    CompiledFilter, SortColumnSpec, compare_tracks_multi_with_options,
};
use crate::core::i18n::Strings;
use crate::core::io::{
    CoverTargetFormat, ReadOptions, SaveOptions, copy_cover_to_clipboard,
    load_cover_from_image_file_typed, paste_cover_from_clipboard,
};
use crate::core::model::{
    CoverArt, CoverEdit, CoverKind, FieldKey, HistoryEntry, HistoryPayload, MultiCoverSummary,
    TagData, Track, TrackSnapshot, UndoHistory,
};
use crate::core::musicbrainz::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineProvider,
};
use crate::core::player::AudioPreviewPlayer;
use crate::core::settings::{
    AppSettings, ColumnDef, FieldSize, TagFamily, TagInputKind, ThemeMode,
};
use crate::core::src_script::{SrcScriptDef, load_src_scripts};
use crate::core::websources::{
    ItunesSearchOptions, WebSourceDef, default_websources_dir, load_web_sources,
};
use crate::worker::{CoverModifyOp, WorkerCommand, WorkerEvent, WorkerHandle};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveDialog {
    None,
    TagToFilename,
    FilenameToTag,
    FilenameToFilename,
    TextToTag,
    TagToTag,
    TrackNumbering,
    QuickAction,
    BatchActions,
    ExtendedTags,
    Export,
    MusicBrainz,
    Columns,
    Options,
    ScanErrors,
    ManageCovers,
    ConfirmClose,
    ConfirmDelete,
    ConfirmStripTags,
}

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

#[derive(Debug, Clone)]
pub struct OnlineImportFields {
    pub title: bool,
    pub artist: bool,
    pub album: bool,
    pub album_artist: bool,
    pub year: bool,
    pub track: bool,
    pub disc: bool,
    pub genre: bool,
    pub label_catno: bool,
    pub ids_and_isrc: bool,
    pub release_meta: bool,
    pub cover: bool,
}

impl Default for OnlineImportFields {
    fn default() -> Self {
        Self {
            title: true,
            artist: true,
            album: true,
            album_artist: true,
            year: true,
            track: true,
            disc: true,
            genre: true,
            label_catno: true,
            ids_and_isrc: true,
            release_meta: true,
            cover: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InlineCellEdit {
    pub track_id: u64,
    pub field_name: String,
    pub buffer: String,
    pub just_started: bool,
}

pub struct DialogState {
    pub active: ActiveDialog,
    pub numbering: NumberingOptions,
    pub batch_tab: BatchTab,
    pub batch_target: FieldTarget,
    pub batch_case_mode: CaseMode,
    pub batch_case_delimiters: String,
    pub batch_case_preserve_upper: bool,
    pub batch_case_sentence_first_only: bool,
    pub batch_custom_target: String,
    pub batch_collapse_spaces: bool,
    pub batch_find: String,
    pub batch_replace_with: String,
    pub batch_replace_cs: bool,
    pub batch_replace_whole: bool,
    pub batch_regex_pattern: String,
    pub batch_regex_replacement: String,
    pub batch_regex_case_insensitive: bool,
    pub batch_regex_whole_words: bool,
    pub batch_format_target: FieldKey,
    pub batch_format_any_target: String,
    pub batch_format_template: String,
    pub batch_guess_source: String,
    pub batch_guess_pattern: String,
    pub batch_codepage: String,
    pub batch_import_field: String,
    pub batch_import_pattern: String,
    pub batch_cleanup_op: CleanupOp,
    pub batch_cleanup_field: String,
    pub batch_cleanup_sep: String,
    pub batch_cleanup_fields_csv: String,
    pub batch_merge_remove_dupes: bool,
    pub cover_batch_op: CoverBatchOp,
    pub cover_batch_pattern: String,
    pub cover_batch_kind: CoverKind,
    pub cover_import_delete_existing: bool,
    pub cover_export_filter: Option<CoverKind>,
    pub cover_export_all: bool,
    pub cover_export_overwrite: CoverExportOverwrite,
    pub cover_export_skip_duplicates: bool,
    pub cover_batch_max_dim: u32,
    pub cover_adjust_format: CoverTargetFormat,
    pub cover_batch_quality: u8,
    pub cover_adjust_max_size_kb: u32,
    pub cover_adjust_filter: Option<CoverKind>,
    pub cover_props_update_type: bool,
    pub cover_props_set_desc: bool,
    pub cover_props_desc: String,
    pub cover_props_filter: Option<CoverKind>,
    pub batch_playlist_tpl: String,
    pub batch_playlist_fmt: PlaylistFormat,
    pub batch_playlist_rel: bool,
    pub batch_playlist_title: String,
    pub batch_playlist_sort: String,
    pub batch_playlist_no_create_dirs: bool,
    pub batch_export_is_playlist: bool,
    pub batch_export_script: String,
    pub batch_export_output: String,
    pub batch_export_append: bool,
    pub batch_export_one_per_dir: bool,
    pub batch_error: Option<String>,
    pub selected_group_idx: usize,
    pub editing_group_idx: Option<usize>,
    pub editing_step_idx: Option<usize>,
    pub editing_step_draft: Option<BatchAction>,
    pub editing_step_custom_target: String,
    pub group_preview_open: bool,
    pub draft_group_name: String,
    pub draft_group_actions: Vec<BatchAction>,
    pub draft_disabled_steps: Vec<usize>,
    pub text_to_tag_content: String,
    pub extended_tab: usize,
    pub extended_target_ids: Vec<u64>,
    pub extended_buffers: BTreeMap<String, String>,
    pub extended_keep: HashMap<String, bool>,
    pub extended_removed: HashSet<String>,
    pub extended_new_field: String,
    pub extended_new_value: String,
    pub extended_lyrics: String,
    pub extended_lyrics_keep: bool,
    pub extended_show_empty_standard: bool,
    pub extended_edit_popup_orig_key: Option<String>,
    pub extended_edit_popup_name: String,
    pub extended_edit_popup_value: String,
    pub extended_covers: Vec<CoverArt>,
    pub extended_covers_keep: bool,
    pub extended_covers_dirty: bool,
    pub extended_cover_idx: usize,
    pub extended_cover_textures: HashMap<String, egui::TextureHandle>,
    pub extended_header_title: String,
    pub export_tab: usize,
    pub export_playlist_opts: PlaylistOptions,
    pub export_format: ExportFormat,
    pub export_custom_header: String,
    pub export_custom_row: String,
    pub export_custom_footer: String,
    pub export_per_file: bool,
    pub export_per_file_expr: String,
    pub export_append: bool,
    pub export_templates: Vec<(String, String)>,
    pub mb_provider: OnlineProvider,
    pub mb_artist_query: String,
    pub mb_album_query: String,
    pub mb_loading: bool,
    pub mb_results: Vec<MbReleaseSummary>,
    pub mb_selected_detail: Option<MbReleaseDetail>,
    pub mb_covers: Vec<CoverArt>,
    pub mb_cover_preview_idx: usize,
    pub mb_cover_resolution: CoverResolution,
    pub mb_fetch_all_covers: bool,
    pub mb_cover_texture: Option<(String, egui::TextureHandle)>,
    pub web_sources: Vec<WebSourceDef>,
    pub src_scripts: Vec<SrcScriptDef>,
    pub mb_fetch_cover: bool,
    pub mb_apply_cover: bool,
    pub mb_cover_only_mode: bool,
    pub mb_cover_zoom_open: bool,
    pub mb_src_search_by_idx: usize,
    pub mb_discogs_mode: DiscogsSearchMode,
    pub mb_itunes_opts: ItunesSearchOptions,
    pub mb_bandcamp_opts: BandcampSearchOptions,
    pub mb_src_settings: HashMap<String, String>,
    pub mb_last_provider: OnlineProvider,
    pub mb_import_fields: OnlineImportFields,
    pub mb_error: Option<String>,
    pub mb_local_track_ids: Vec<Option<u64>>,
    pub mb_track_offset: usize,
    pub options_tab: usize,
    pub mapping_family: TagFamily,
    pub mapping_source: String,
    pub mapping_target: String,
    pub col_new_name: String,
    pub col_new_value: String,
    pub col_new_edit: String,
    pub col_new_sort: String,
    pub col_new_numeric: bool,
    pub tp_new_label: String,
    pub tp_new_field: String,
    pub tp_new_default: String,
    pub tp_new_kind: TagInputKind,
    pub tp_new_size: FieldSize,
    pub genre_new_input: String,
    pub tool_new_name: String,
    pub tool_new_exe: String,
    pub tool_new_args: String,
    pub tool_new_all: bool,
    pub manage_covers_list: Vec<CoverArt>,
    pub manage_covers_merge: bool,
    pub manage_covers_textures: HashMap<String, egui::TextureHandle>,
    pub cover_zoom_open: bool,
    pub library_stats: Option<crate::core::library_db::LibraryStats>,
}

impl Default for DialogState {
    fn default() -> Self {
        Self {
            active: ActiveDialog::None,
            numbering: NumberingOptions::default(),
            batch_tab: BatchTab::Case,
            batch_target: FieldTarget::AllTextFields,
            batch_case_mode: CaseMode::TitleCase,
            batch_case_delimiters: String::new(),
            batch_case_preserve_upper: false,
            batch_case_sentence_first_only: false,
            batch_custom_target: String::new(),
            batch_collapse_spaces: true,
            batch_find: String::new(),
            batch_replace_with: String::new(),
            batch_replace_cs: false,
            batch_replace_whole: false,
            batch_regex_pattern: String::new(),
            batch_regex_replacement: String::new(),
            batch_regex_case_insensitive: true,
            batch_regex_whole_words: false,
            batch_format_target: FieldKey::AlbumArtist,
            batch_format_any_target: "ALBUMARTIST".to_string(),
            batch_format_template: "%artist%".to_string(),
            batch_guess_source: "%title%".to_string(),
            batch_guess_pattern: "%artist% - %title%".to_string(),
            batch_codepage: "windows-1250".to_string(),
            batch_import_field: "UNSYNCEDLYRICS".to_string(),
            batch_import_pattern: "%artist% - %title%.txt".to_string(),
            batch_cleanup_op: CleanupOp::SplitField,
            batch_cleanup_field: "GENRE".to_string(),
            batch_cleanup_sep: "; ".to_string(),
            batch_cleanup_fields_csv: "COMMENT, ENCODER".to_string(),
            batch_merge_remove_dupes: false,
            cover_batch_op: CoverBatchOp::ImportFromFile,
            cover_batch_pattern: "folder.jpg".to_string(),
            cover_batch_kind: CoverKind::Front,
            cover_import_delete_existing: false,
            cover_export_filter: None,
            cover_export_all: false,
            cover_export_overwrite: CoverExportOverwrite::Rename,
            cover_export_skip_duplicates: false,
            cover_batch_max_dim: 1000,
            cover_adjust_format: CoverTargetFormat::Jpeg,
            cover_batch_quality: 90,
            cover_adjust_max_size_kb: 0,
            cover_adjust_filter: None,
            cover_props_update_type: true,
            cover_props_set_desc: false,
            cover_props_desc: String::new(),
            cover_props_filter: None,
            batch_playlist_tpl: "%album%.m3u8".to_string(),
            batch_playlist_fmt: PlaylistFormat::M3u8,
            batch_playlist_rel: true,
            batch_playlist_title: "%artist% - %title%".to_string(),
            batch_playlist_sort: String::new(),
            batch_playlist_no_create_dirs: false,
            batch_export_is_playlist: true,
            batch_export_script: "%track%\t%artist%\t%title%\n".to_string(),
            batch_export_output: "%_folderpath%export.txt".to_string(),
            batch_export_append: false,
            batch_export_one_per_dir: false,
            batch_error: None,
            selected_group_idx: 0,
            editing_group_idx: None,
            editing_step_idx: None,
            editing_step_draft: None,
            editing_step_custom_target: String::new(),
            group_preview_open: false,
            draft_group_name: String::new(),
            draft_group_actions: Vec::new(),
            draft_disabled_steps: Vec::new(),
            text_to_tag_content: String::new(),
            extended_tab: 0,
            extended_target_ids: Vec::new(),
            extended_buffers: BTreeMap::new(),
            extended_keep: HashMap::new(),
            extended_removed: HashSet::new(),
            extended_new_field: String::new(),
            extended_new_value: String::new(),
            extended_lyrics: String::new(),
            extended_lyrics_keep: false,
            extended_show_empty_standard: false,
            extended_edit_popup_orig_key: None,
            extended_edit_popup_name: String::new(),
            extended_edit_popup_value: String::new(),
            extended_covers: Vec::new(),
            extended_covers_keep: false,
            extended_covers_dirty: false,
            extended_cover_idx: 0,
            extended_cover_textures: HashMap::new(),
            extended_header_title: String::new(),
            export_tab: 0,
            export_playlist_opts: PlaylistOptions::default(),
            export_format: ExportFormat::Csv,
            export_custom_header: "Artist\tAlbum\tTrack\tTitle\n".to_string(),
            export_custom_row: "%artist%\t%album%\t%track%\t%title%\n".to_string(),
            export_custom_footer: String::new(),
            export_per_file: false,
            export_per_file_expr: "%_folderpath%export.txt".to_string(),
            export_append: false,
            export_templates: load_export_templates(None),
            mb_provider: OnlineProvider::MusicBrainz,
            mb_artist_query: String::new(),
            mb_album_query: String::new(),
            mb_loading: false,
            mb_results: Vec::new(),
            mb_selected_detail: None,
            mb_covers: Vec::new(),
            mb_cover_preview_idx: 0,
            mb_cover_resolution: CoverResolution::Medium500,
            mb_fetch_all_covers: false,
            mb_cover_texture: None,
            web_sources: load_web_sources(None),
            src_scripts: load_src_scripts(&default_websources_dir()),
            mb_fetch_cover: true,
            mb_apply_cover: true,
            mb_cover_only_mode: false,
            mb_cover_zoom_open: false,
            mb_src_search_by_idx: 0,
            mb_discogs_mode: DiscogsSearchMode::ArtistAlbum,
            mb_itunes_opts: ItunesSearchOptions::default(),
            mb_bandcamp_opts: BandcampSearchOptions::default(),
            mb_src_settings: HashMap::new(),
            mb_last_provider: OnlineProvider::MusicBrainz,
            mb_import_fields: OnlineImportFields::default(),
            mb_error: None,
            mb_local_track_ids: Vec::new(),
            mb_track_offset: 0,
            options_tab: 0,
            mapping_family: TagFamily::Id3v2,
            mapping_source: String::new(),
            mapping_target: String::new(),
            col_new_name: String::new(),
            col_new_value: String::new(),
            col_new_edit: String::new(),
            col_new_sort: String::new(),
            col_new_numeric: false,
            tp_new_label: String::new(),
            tp_new_field: String::new(),
            tp_new_default: String::new(),
            tp_new_kind: TagInputKind::Text,
            tp_new_size: FieldSize::Full,
            genre_new_input: String::new(),
            tool_new_name: String::new(),
            tool_new_exe: String::new(),
            tool_new_args: "\"%_path%\"".to_string(),
            tool_new_all: false,
            manage_covers_list: Vec::new(),
            manage_covers_merge: false,
            manage_covers_textures: HashMap::new(),
            cover_zoom_open: false,
            library_stats: None,
        }
    }
}

impl DialogState {
    pub fn effective_batch_target(&self) -> FieldTarget {
        if let FieldTarget::Custom(_) = &self.batch_target {
            let trimmed = self.batch_custom_target.trim().to_ascii_uppercase();
            if !trimmed.is_empty() {
                return FieldTarget::Custom(trimmed);
            }
        }
        self.batch_target.clone()
    }

    pub fn current_batch_action(&self) -> BatchAction {
        let target = self.effective_batch_target();
        match self.batch_tab {
            BatchTab::Case => {
                if self.batch_case_delimiters.trim().is_empty()
                    && !self.batch_case_preserve_upper
                    && !self.batch_case_sentence_first_only
                {
                    BatchAction::ChangeCase {
                        target,
                        mode: self.batch_case_mode,
                    }
                } else {
                    BatchAction::ChangeCaseCustom {
                        target,
                        mode: self.batch_case_mode,
                        word_delimiters: self.batch_case_delimiters.clone(),
                        preserve_uppercase: self.batch_case_preserve_upper,
                        sentence_first_only: self.batch_case_sentence_first_only,
                    }
                }
            }
            BatchTab::Trim => BatchAction::TrimWhitespace {
                target,
                collapse_inner: self.batch_collapse_spaces,
            },
            BatchTab::SimpleReplace => BatchAction::SimpleReplace {
                target,
                find: self.batch_find.clone(),
                replace: self.batch_replace_with.clone(),
                case_sensitive: self.batch_replace_cs,
                whole_words: self.batch_replace_whole,
            },
            BatchTab::Regex => BatchAction::RegexReplace {
                target,
                pattern: self.batch_regex_pattern.clone(),
                replacement: self.batch_regex_replacement.clone(),
                case_insensitive: self.batch_regex_case_insensitive,
                whole_words: self.batch_regex_whole_words,
            },
            BatchTab::Guess => BatchAction::GuessValues {
                source_template: self.batch_guess_source.clone(),
                target_pattern: self.batch_guess_pattern.clone(),
            },
            BatchTab::Codepage => BatchAction::ConvertCodepage {
                target,
                codepage: self.batch_codepage.clone(),
            },
            BatchTab::ImportText => BatchAction::ImportTextFile {
                target_field: self.batch_import_field.clone(),
                file_pattern: self.batch_import_pattern.clone(),
            },
            BatchTab::Cleanup => match self.batch_cleanup_op {
                CleanupOp::SplitField => BatchAction::SplitFieldBySeparator {
                    field_name: self.batch_cleanup_field.clone(),
                    separator: self.batch_cleanup_sep.clone(),
                },
                CleanupOp::MergeDuplicate => BatchAction::MergeDuplicateFields {
                    field_name: self.batch_cleanup_field.clone(),
                    separator: self.batch_cleanup_sep.clone(),
                    remove_duplicates: self.batch_merge_remove_dupes,
                },
                CleanupOp::RemoveDuplicate => BatchAction::RemoveDuplicateFields {
                    field_name: (!self.batch_cleanup_field.trim().is_empty())
                        .then(|| self.batch_cleanup_field.trim().to_string()),
                },
                CleanupOp::RemoveFields => BatchAction::RemoveFields {
                    fields: self
                        .batch_cleanup_fields_csv
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                },
                CleanupOp::RemoveFieldsExcept => BatchAction::RemoveFieldsExcept {
                    keep_fields: self
                        .batch_cleanup_fields_csv
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                },
            },
            BatchTab::ExportPlaylist => {
                if self.batch_export_is_playlist {
                    BatchAction::GeneratePlaylistStep {
                        template_path: self.batch_playlist_tpl.clone(),
                        format: self.batch_playlist_fmt,
                        relative_paths: self.batch_playlist_rel,
                        title_template: self.batch_playlist_title.clone(),
                        sort_pattern: self.batch_playlist_sort.clone(),
                        no_create_dirs: self.batch_playlist_no_create_dirs,
                    }
                } else {
                    BatchAction::ExportStep {
                        script: self.batch_export_script.clone(),
                        output_path_pattern: self.batch_export_output.clone(),
                        append: self.batch_export_append,
                        one_file_per_dir: self.batch_export_one_per_dir,
                    }
                }
            }
            BatchTab::Format | BatchTab::CoverActions | BatchTab::Groups => {
                let fnm = self.batch_format_any_target.trim().to_ascii_uppercase();
                if let Some(fk) = FieldKey::from_name(&fnm) {
                    BatchAction::FormatField {
                        target: fk,
                        template: self.batch_format_template.clone(),
                        pad_track: true,
                    }
                } else {
                    BatchAction::FormatAnyField {
                        field_name: fnm,
                        template: self.batch_format_template.clone(),
                        pad_track: true,
                    }
                }
            }
        }
    }

    pub fn current_cover_action(&self) -> CoverBatchAction {
        match self.cover_batch_op {
            CoverBatchOp::ImportFromFile => CoverBatchAction::ImportFromFile {
                pattern: self.cover_batch_pattern.clone(),
                pic_type: self.cover_batch_kind,
                delete_existing: self.cover_import_delete_existing,
            },
            CoverBatchOp::ExportToFile => CoverBatchAction::ExportToFile {
                pattern: self.cover_batch_pattern.clone(),
                filter_kind: self.cover_export_filter,
                export_all: self.cover_export_all,
                overwrite_mode: self.cover_export_overwrite,
                skip_duplicates: self.cover_export_skip_duplicates,
            },
            CoverBatchOp::AdjustCover => CoverBatchAction::AdjustCover {
                max_dim: (self.cover_batch_max_dim > 0).then_some(self.cover_batch_max_dim),
                target_format: self.cover_adjust_format,
                quality: self.cover_batch_quality.clamp(10, 100),
                max_size_kb: (self.cover_adjust_max_size_kb > 0)
                    .then_some(self.cover_adjust_max_size_kb),
                filter_kind: self.cover_adjust_filter,
            },
            CoverBatchOp::SetProperties => CoverBatchAction::SetCoverProperties {
                pic_type: self.cover_batch_kind,
                description: self
                    .cover_props_set_desc
                    .then(|| self.cover_props_desc.clone()),
                update_type: self.cover_props_update_type,
                filter_kind: self.cover_props_filter,
            },
        }
    }
}

#[derive(Debug, Default)]
pub struct WorkerStatus {
    pub scanning: bool,
    pub scan_done: usize,
    pub scan_total: usize,
    pub scan_errors: usize,
    pub saving: bool,
    pub save_done: usize,
    pub save_total: usize,
    pub renaming: bool,
}

pub struct KrateApp {
    pub settings: AppSettings,
    pub tracks: Vec<Track>,
    pub track_index_by_id: HashMap<u64, usize>,
    pub visible_indices: Vec<usize>,
    pub selected_ids: HashSet<u64>,
    pub selection_anchor_vis_idx: Option<usize>,
    pub scroll_to_vis_idx: Option<usize>,
    pub last_clicked_edit_field: String,

    pub filter_query: String,
    pub filter_focus_requested: bool,
    pub sort_stack: Vec<SortColumnSpec>,
    pub manual_order_mode: bool,
    pub view_dirty: bool,
    pub sort_needed: bool,

    pub history: UndoHistory,
    pub removed_undo_stack: Vec<Vec<(usize, Track)>>,
    pub inline_edit: Option<InlineCellEdit>,
    pub tag_clipboard: Vec<(TagData, Option<Vec<CoverArt>>)>,

    pub editor_buffers: HashMap<String, String>,
    pub editor_keep: HashMap<String, bool>,
    pub editor_sync_needed: bool,

    pub loaded_covers: HashMap<u64, Vec<CoverArt>>,
    pub pending_cover_loads: HashSet<u64>,
    pub pending_cover_history: Option<(String, Vec<TrackSnapshot>)>,
    pub cover_texture: Option<(u64, usize, egui::TextureHandle)>,
    pub selected_cover_idx: usize,
    pub cover_drop_rect: Option<egui::Rect>,

    pub last_scan_paths: Vec<PathBuf>,
    pub pending_delete_ids: Vec<u64>,
    pub pending_strip_ids: Vec<u64>,

    pub player: AudioPreviewPlayer,
    pub scan_error_log: Vec<(PathBuf, String)>,

    pub allow_close: bool,
    pub pending_close_after_save: bool,

    pub worker: WorkerHandle,
    pub worker_status: WorkerStatus,
    pub status_message: String,
    pub dialogs: DialogState,
    pub ipc_rx: Option<std::sync::mpsc::Receiver<(Vec<PathBuf>, bool)>>,
}

impl KrateApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut settings: AppSettings = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        settings.normalize();

        apply_theme(&cc.egui_ctx, settings.theme);

        let ctx_clone = cc.egui_ctx.clone();
        let worker = WorkerHandle::spawn(Arc::new(move || {
            ctx_clone.request_repaint();
        }));

        let initial_msg = settings.locale.strings().ready_hint.to_string();
        let dialogs = DialogState {
            numbering: settings.numbering_options.clone(),
            ..Default::default()
        };

        Self {
            settings,
            tracks: Vec::new(),
            track_index_by_id: HashMap::new(),
            visible_indices: Vec::new(),
            selected_ids: HashSet::new(),
            selection_anchor_vis_idx: None,
            scroll_to_vis_idx: None,
            last_clicked_edit_field: "TITLE".to_string(),
            filter_query: String::new(),
            filter_focus_requested: false,
            sort_stack: vec![SortColumnSpec::default()],
            manual_order_mode: false,
            view_dirty: false,
            sort_needed: false,
            history: UndoHistory::default(),
            removed_undo_stack: Vec::new(),
            inline_edit: None,
            tag_clipboard: Vec::new(),
            editor_buffers: HashMap::new(),
            editor_keep: HashMap::new(),
            editor_sync_needed: true,
            loaded_covers: HashMap::new(),
            pending_cover_loads: HashSet::new(),
            pending_cover_history: None,
            cover_texture: None,
            selected_cover_idx: 0,
            cover_drop_rect: None,
            last_scan_paths: Vec::new(),
            pending_delete_ids: Vec::new(),
            pending_strip_ids: Vec::new(),
            player: AudioPreviewPlayer::default(),
            scan_error_log: Vec::new(),
            allow_close: false,
            pending_close_after_save: false,
            worker,
            worker_status: WorkerStatus::default(),
            status_message: initial_msg,
            dialogs,
            ipc_rx: None,
        }
    }

    pub fn strings(&self) -> &'static Strings {
        self.settings.locale.strings()
    }

    pub fn capture_snapshots(&self, ids: &[u64]) -> Vec<TrackSnapshot> {
        ids.iter()
            .filter_map(|id| self.track_index_by_id.get(id).map(|&idx| &self.tracks[idx]))
            .map(TrackSnapshot::from_track)
            .collect()
    }

    pub fn push_tag_history(
        &mut self,
        label: impl Into<String>,
        before: Vec<TrackSnapshot>,
        coalesce_tag: Option<(u64, FieldKey)>,
    ) {
        let ids: Vec<u64> = before.iter().map(|s| s.track_id).collect();
        let after = self.capture_snapshots(&ids);
        let changed = before
            .iter()
            .zip(after.iter())
            .any(|(b, a)| b.tags != a.tags || b.cover_edit != a.cover_edit);
        if changed {
            self.history.push(HistoryEntry {
                label: label.into(),
                payload: HistoryPayload::Tags { before, after },
                coalesce_tag,
            });
        }
    }

    fn apply_snapshots(&mut self, snaps: &[TrackSnapshot]) {
        for snap in snaps {
            if let Some(&idx) = self.track_index_by_id.get(&snap.track_id) {
                self.tracks[idx].current_tags = snap.tags.clone();
                self.tracks[idx].cover_edit = snap.cover_edit.clone();
            }
        }
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
    }

    pub fn undo(&mut self) {
        let s = self.strings();
        if let Some(entry) = self.history.pop_undo() {
            let label = entry.label.clone();
            match entry.payload {
                HistoryPayload::Tags { before, .. } => {
                    self.apply_snapshots(&before);
                }
                HistoryPayload::Rename { moves } => {
                    let jobs: Vec<(u64, PathBuf, PathBuf)> = moves
                        .into_iter()
                        .map(|(id, old_p, new_p)| (id, new_p, old_p))
                        .collect();
                    self.worker_status.renaming = true;
                    self.worker.send(WorkerCommand::MoveTracksExact {
                        jobs,
                        label: format!("{} {label}", s.undone_prefix),
                    });
                }
            }
            self.status_message = format!("{} {label}", s.undone_prefix);
        }
    }

    pub fn redo(&mut self) {
        let s = self.strings();
        if let Some(entry) = self.history.pop_redo() {
            let label = entry.label.clone();
            match entry.payload {
                HistoryPayload::Tags { after, .. } => {
                    self.apply_snapshots(&after);
                }
                HistoryPayload::Rename { moves } => {
                    self.worker_status.renaming = true;
                    self.worker.send(WorkerCommand::MoveTracksExact {
                        jobs: moves,
                        label: format!("{} {label}", s.redone_prefix),
                    });
                }
            }
            self.status_message = format!("{} {label}", s.redone_prefix);
        }
    }

    pub fn open_folder_dialog(&mut self, append: bool) {
        let mut dlg = rfd::FileDialog::new();
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(folder) = dlg.pick_folder() {
            self.settings.last_folder = Some(folder.display().to_string());
            self.settings.record_recent_folder(&folder);
            self.scan_paths(vec![folder], append);
        }
    }

    pub fn open_playlist_dialog(&mut self, append: bool) {
        let mut dlg = rfd::FileDialog::new()
            .add_filter("Playlists & CUE", &["m3u", "m3u8", "pls", "cue"]);
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(pl_path) = dlg.pick_file() {
            match parse_playlist_or_cue_paths(&pl_path) {
                Ok(paths) if !paths.is_empty() => {
                    if let Some(parent) = pl_path.parent() {
                        self.settings.last_folder = Some(parent.display().to_string());
                    }
                    self.scan_paths_with_order(paths, append, true);
                }
                Ok(_) => {
                    self.status_message = "Playlist / CUE contains no audio entries.".to_string();
                }
                Err(e) => {
                    self.status_message = e;
                }
            }
        }
    }

    pub fn batch_generate_playlists_selected(&mut self) {
        let targets = self.target_tracks_for_tool();
        if targets.is_empty() {
            return;
        }
        let pat = self.settings.playlist_batch_pattern.clone();
        let opts = self.dialogs.export_playlist_opts.clone();
        if let Err(e) = generate_playlists_per_folder(&targets, &pat, &opts) {
            self.status_message = e;
        } else {
            self.status_message = "Generated playlists per folder.".to_string();
        }
    }

    pub fn import_cue_tags_dialog(&mut self) {
        let mut dlg = rfd::FileDialog::new().add_filter("CUE Sheet", &["cue"]);
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        let Some(cue_path) = dlg.pick_file() else {
            return;
        };
        let sheet = match parse_cue_sheet(&cue_path) {
            Ok(s) => s,
            Err(e) => {
                self.status_message = e;
                return;
            }
        };
        if sheet.tracks.is_empty() {
            self.status_message = "CUE sheet has no tracks.".to_string();
            return;
        }
        let targets: Vec<u64> = self.target_tracks_for_tool().iter().map(|t| t.id).collect();
        if targets.is_empty() {
            self.status_message = "Load audio files first before importing CUE tags.".to_string();
            return;
        }
        let before = self.capture_snapshots(&targets);
        let total_str = format!("{:02}", sheet.tracks.len());
        let mut applied = 0usize;
        for (pos, id) in targets.into_iter().enumerate() {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                let tr_path = self.tracks[idx].path.clone();
                let cue_tr = sheet
                    .tracks
                    .iter()
                    .find(|ct| ct.file_path.as_ref() == Some(&tr_path))
                    .or_else(|| sheet.tracks.get(pos));
                if let Some(ct) = cue_tr {
                    let tags = &mut self.tracks[idx].current_tags;
                    if !ct.title.is_empty() {
                        tags.title = ct.title.clone();
                    }
                    let artist = if !ct.performer.is_empty() {
                        ct.performer.clone()
                    } else {
                        sheet.album_performer.clone()
                    };
                    if !artist.is_empty() {
                        tags.artist = artist;
                    }
                    if !sheet.album_title.is_empty() {
                        tags.album = sheet.album_title.clone();
                    }
                    if !sheet.album_performer.is_empty() {
                        tags.album_artist = sheet.album_performer.clone();
                    }
                    if !sheet.genre.is_empty() {
                        tags.genre = sheet.genre.clone();
                    }
                    if !sheet.year.is_empty() {
                        tags.year = sheet.year.clone();
                    }
                    tags.track = format!("{:02}", ct.track_number);
                    tags.track_total = total_str.clone();
                    applied += 1;
                }
            }
        }
        self.push_tag_history("Import CUE tags", before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!("Imported CUE tags onto {applied} track(s).");
        self.maybe_auto_save();
    }

    pub fn execute_action_groups(&mut self, groups: &[ActionGroup]) -> Result<usize, String> {
        let target_ids: Vec<u64> = self.target_tracks_for_tool().iter().map(|t| t.id).collect();
        let id_set: HashSet<u64> = target_ids.iter().copied().collect();
        let before = self.capture_snapshots(&target_ids);
        let mut total_count = 0usize;

        for group in groups {
            for (step_idx, act) in group.actions.iter().enumerate() {
                if group.disabled_steps.contains(&step_idx) {
                    continue;
                }
                match act {
                    BatchAction::Cover(c_act) => {
                        let cover_tracks: Vec<Track> = target_ids
                            .iter()
                            .filter_map(|id| {
                                self.track_index_by_id.get(id).map(|&i| self.tracks[i].clone())
                            })
                            .collect();
                        if !cover_tracks.is_empty() {
                            self.worker.send(WorkerCommand::RunCoverBatch {
                                tracks: cover_tracks,
                                action: c_act.clone(),
                            });
                        }
                    }
                    _ => {
                        let refs = self.target_tracks_for_tool();
                        let rename_jobs = collect_filename_renames(&refs, act).unwrap_or_default();
                        let dir_jobs = collect_directory_renames(&refs, act).unwrap_or_default();
                        total_count += apply_batch_action(&mut self.tracks, &id_set, act)?;
                        if !rename_jobs.is_empty() {
                            self.worker_status.renaming = true;
                            self.worker.send(WorkerCommand::RenameTracks {
                                jobs: rename_jobs,
                                prune_empty_dirs: self.settings.prune_empty_dirs_on_move,
                                move_companion_files: self.settings.move_companion_files_on_rename,
                            });
                        }
                        if !dir_jobs.is_empty() {
                            self.worker_status.renaming = true;
                            self.worker.send(WorkerCommand::RenameDirectories { jobs: dir_jobs });
                        }
                    }
                }
            }
        }
        let _ = apply_action_group;
        let label = if groups.len() == 1 {
            format!("{} {}", self.strings().hist_action_group_prefix, groups[0].name)
        } else {
            format!("{} ({} groups)", self.strings().hist_action_group_prefix, groups.len())
        };
        self.push_tag_history(label, before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.maybe_auto_save();
        Ok(total_count)
    }

    pub fn launch_external_tool(&mut self, idx: usize) {
        let Some(tool) = self.settings.external_tools.get(idx).cloned() else {
            return;
        };
        let targets: Vec<&Track> = if tool.for_all_selected {
            self.selected_tracks_in_display_order()
        } else {
            self.selected_tracks_in_display_order()
                .into_iter()
                .take(1)
                .collect()
        };
        if targets.is_empty() {
            self.status_message = "Select at least one track to run an external tool.".to_string();
            return;
        }
        let mut launched = 0usize;
        for (i, tr) in targets.iter().enumerate() {
            let expanded = crate::core::pattern::format_track_template(
                tr,
                i + 1,
                targets.len(),
                &tool.args_template,
                false,
            );
            let args = split_command_args(&expanded);
            let mut cmd = std::process::Command::new(&tool.executable);
            if args.is_empty() {
                cmd.arg(&tr.path);
            } else {
                cmd.args(&args);
            }
            if cmd.spawn().is_ok() {
                launched += 1;
            }
        }
        self.status_message = if launched > 0 {
            format!("Launched '{}' for {launched} track(s).", tool.name)
        } else {
            format!("Failed to launch '{}'.", tool.executable)
        };
    }

    pub fn open_files_dialog(&mut self, append: bool) {
        let mut dlg = rfd::FileDialog::new().add_filter(
            "Audio",
            &[
                "mp3", "mp2", "mp1", "flac", "ogg", "oga", "opus", "m4a", "m4b", "m4p", "m4v",
                "mp4", "aac", "wav", "aiff", "aif", "aifc", "wma", "asf", "mka", "mkv", "webm",
                "wv", "mpc", "ape", "spx", "dsf", "dff", "tak", "tta", "ofr", "ofs",
            ],
        );
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(files) = dlg.pick_files()
            && !files.is_empty()
        {
            if let Some(parent) = files[0].parent() {
                self.settings.last_folder = Some(parent.display().to_string());
            }
            self.scan_paths(files, append);
        }
    }

    pub fn scan_paths(&mut self, paths: Vec<PathBuf>, append: bool) {
        self.scan_paths_with_order(paths, append, false);
    }

    pub fn scan_paths_with_order(&mut self, paths: Vec<PathBuf>, append: bool, preserve_order: bool) {
        if paths.is_empty() {
            return;
        }
        if preserve_order {
            self.manual_order_mode = true;
        } else if !append {
            self.manual_order_mode = false;
        }
        if append {
            for p in &paths {
                if !self.last_scan_paths.contains(p) {
                    self.last_scan_paths.push(p.clone());
                }
            }
        } else {
            self.last_scan_paths = paths.clone();
        }
        self.worker.send(WorkerCommand::ScanPaths {
            paths,
            append,
            recursive: self.settings.scan_subdirectories,
            options: ReadOptions {
                tag_config: self.settings.tag_config.clone(),
                field_mappings: self.settings.field_mappings.clone(),
                list_chapters_as_files: self.settings.list_chapters_as_files,
                library_enabled: self.settings.library_enabled,
                library_include_dirs: self.settings.library_include_dirs.clone(),
                library_db_path: self
                    .settings
                    .library_enabled
                    .then(crate::core::settings::default_library_db_path),
            },
        });
    }

    pub fn refresh_workspace(&mut self) {
        if !self.last_scan_paths.is_empty() {
            let paths = self.last_scan_paths.clone();
            self.scan_paths(paths, false);
        } else if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                self.scan_paths(vec![p], false);
            }
        }
    }

    pub fn save_dirty_tracks(&mut self, only_selected: bool) {
        let s = self.strings();
        let to_save: Vec<Track> = self
            .tracks
            .iter()
            .filter(|t| t.is_dirty() && (!only_selected || self.selected_ids.contains(&t.id)))
            .cloned()
            .collect();

        if to_save.is_empty() {
            self.status_message = s.no_modified_to_save.to_string();
            return;
        }

        self.dispatch_save_tracks(to_save);
    }

    pub fn force_rewrite_selected_tracks(&mut self) {
        let to_save: Vec<Track> = self
            .target_tracks_for_tool()
            .into_iter()
            .cloned()
            .collect();
        if to_save.is_empty() {
            return;
        }
        self.dispatch_save_tracks(to_save);
    }

    pub fn maybe_auto_save(&mut self) {
        if self.settings.auto_save_on_batch && !self.worker_status.saving && self.dirty_count() > 0 {
            self.save_dirty_tracks(false);
        }
    }

    pub fn optimize_flac_selected(&mut self) {
        let paths: Vec<PathBuf> = self
            .target_tracks_for_tool()
            .into_iter()
            .filter(|t| {
                t.path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("flac"))
            })
            .map(|t| t.path.clone())
            .collect();
        if paths.is_empty() {
            self.status_message = "No FLAC files selected to optimize.".to_string();
            return;
        }
        self.status_message = format!("Optimizing {} FLAC file(s)...", paths.len());
        self.worker.send(WorkerCommand::OptimizeFlac { paths });
    }

    fn dispatch_save_tracks(&mut self, to_save: Vec<Track>) {
        let s = self.strings();
        let id3v1_trunc_count = if self.settings.tag_config.write.id3v1 {
            to_save
                .iter()
                .filter(|t| !crate::core::io::id3v1_truncation_warnings(t).is_empty())
                .count()
        } else {
            0
        };
        self.worker_status.saving = true;
        self.worker_status.save_done = 0;
        self.worker_status.save_total = to_save.len();
        self.status_message = if id3v1_trunc_count > 0 {
            format!(
                "{} {} (ID3v1 >30 chars truncated on {id3v1_trunc_count} file(s))",
                to_save.len(),
                s.saving_progress_suffix
            )
        } else {
            format!("{} {}", to_save.len(), s.saving_progress_suffix)
        };
        self.worker.send(WorkerCommand::SaveTracks {
            tracks: to_save,
            options: SaveOptions {
                use_id3v23: self.settings.use_id3v23,
                remove_others: self.settings.remove_legacy_tags,
                tag_config: self.settings.tag_config.clone(),
                preserve_mtime: self.settings.preserve_mtime,
                field_mappings: self.settings.field_mappings.clone(),
                library_db_path: self
                    .settings
                    .library_enabled
                    .then(crate::core::settings::default_library_db_path),
            },
        });
    }

    pub fn copy_tags_selected(&mut self) {
        let selected = self.selected_tracks_in_display_order();
        if selected.is_empty() {
            return;
        }
        let mut entries = Vec::with_capacity(selected.len());
        for tr in &selected {
            let covers = self.track_effective_covers(tr.id);
            entries.push((tr.current_tags.clone(), covers));
        }
        let count = entries.len();
        if let Ok(json) = serde_json::to_string(&selected.iter().map(|t| &t.current_tags).collect::<Vec<_>>())
            && let Ok(mut cb) = arboard::Clipboard::new()
        {
            let _ = cb.set_text(format!("KRATE_TAGS_V1:{json}"));
        }
        self.tag_clipboard = entries;
        self.status_message = format!("Copied tags from {count} track(s).");
    }

    pub fn cut_tags_selected(&mut self) {
        self.copy_tags_selected();
        let s = self.strings();
        let ids: Vec<u64> = self
            .selected_tracks_in_display_order()
            .iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&ids);
        for &id in &ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].current_tags.clear_all();
                self.tracks[idx].cover_edit = CoverEdit::Modified(Vec::new());
            }
        }
        self.push_tag_history(s.hist_cut_tags, before, None);
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!("Cut tags from {} track(s).", ids.len());
    }

    pub fn paste_tags_selected(&mut self) {
        let s = self.strings();
        let mut entries = self.tag_clipboard.clone();
        if entries.is_empty()
            && let Ok(mut cb) = arboard::Clipboard::new()
            && let Ok(txt) = cb.get_text()
            && let Some(payload) = txt.strip_prefix("KRATE_TAGS_V1:")
            && let Ok(parsed) = serde_json::from_str::<Vec<TagData>>(payload)
        {
            entries = parsed.into_iter().map(|t| (t, None)).collect();
        }
        if entries.is_empty() {
            self.status_message = "Tag clipboard is empty.".to_string();
            return;
        }
        let ids: Vec<u64> = self
            .selected_tracks_in_display_order()
            .iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&ids);
        for (pos, &id) in ids.iter().enumerate() {
            let (tags, covers_opt) = &entries[pos % entries.len()];
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].current_tags = tags.clone();
                if let Some(covers) = covers_opt {
                    self.tracks[idx].cover_edit = CoverEdit::Modified(covers.clone());
                }
            }
        }
        self.push_tag_history(s.hist_paste_tags, before, None);
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!("Pasted tags to {} track(s) (Ctrl+S to save).", ids.len());
    }

    pub fn has_tag_clipboard(&self) -> bool {
        !self.tag_clipboard.is_empty()
    }

    pub fn revert_selected(&mut self) {
        let s = self.strings();
        let dirty_ids: Vec<u64> = self
            .selected_ids
            .iter()
            .copied()
            .filter(|id| {
                self.track_index_by_id
                    .get(id)
                    .is_some_and(|&idx| self.tracks[idx].is_dirty())
            })
            .collect();
        if dirty_ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&dirty_ids);
        for &id in &dirty_ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].revert_all();
            }
        }
        self.push_tag_history(s.hist_revert_selected, before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!("{} {}", dirty_ids.len(), s.reverted_selected_suffix);
    }

    pub fn revert_all_dirty(&mut self) {
        let s = self.strings();
        let dirty_ids: Vec<u64> = self
            .tracks
            .iter()
            .filter(|t| t.is_dirty())
            .map(|t| t.id)
            .collect();
        if dirty_ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&dirty_ids);
        for &id in &dirty_ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].revert_all();
            }
        }
        self.push_tag_history(s.hist_revert_all, before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.status_message = format!(
            "{} {} {}",
            s.reverted_all_prefix,
            dirty_ids.len(),
            s.reverted_all_suffix
        );
    }

    pub fn replace_selected_cover_from_dialog(&mut self, append: bool) {
        if self.selected_ids.is_empty() {
            return;
        }
        if let Some(img_path) = rfd::FileDialog::new()
            .add_filter("Images", &["jpg", "jpeg", "png", "webp", "bmp", "gif"])
            .pick_file()
        {
            self.apply_cover_from_image_path(&img_path, CoverKind::Front, append);
        }
    }

    pub fn apply_cover_from_image_path(
        &mut self,
        img_path: &Path,
        kind: CoverKind,
        append: bool,
    ) {
        let s = self.strings();
        match load_cover_from_image_file_typed(img_path, kind) {
            Ok(art) => {
                if append {
                    self.append_cover_to_selected(art);
                } else {
                    self.apply_cover_to_selected(Some(art));
                }
                self.status_message = format!(
                    "{} ({}).",
                    s.cover_set_prefix,
                    img_path.file_name().and_then(|n| n.to_str()).unwrap_or("")
                );
            }
            Err(err) => {
                self.status_message = err;
            }
        }
    }

    pub fn apply_cover_to_selected(&mut self, cover: Option<CoverArt>) {
        let list = cover.map(|c| vec![c]).unwrap_or_default();
        let label = if list.is_empty() {
            self.strings().hist_cover_remove
        } else {
            self.strings().hist_cover_replace
        };
        self.apply_cover_list_to_selected(list, label);
    }

    pub fn apply_cover_list_to_selected(&mut self, covers: Vec<CoverArt>, label: &str) {
        let ids: Vec<u64> = self.selected_ids.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&ids);
        for &id in &ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                self.tracks[idx].cover_edit = CoverEdit::Modified(covers.clone());
            }
        }
        self.push_tag_history(label, before, None);
        self.selected_cover_idx = 0;
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
    }

    fn needs_disk_cover_read(&self, ids: &[u64]) -> bool {
        ids.iter().any(|id| {
            self.track_index_by_id.get(id).is_some_and(|&idx| {
                matches!(
                    self.tracks[idx].cover_edit,
                    CoverEdit::Unchanged { cover_count } if cover_count > 0
                ) && !self.loaded_covers.contains_key(id)
            })
        })
    }

    pub fn append_cover_to_selected(&mut self, art: CoverArt) {
        let s = self.strings();
        let ids: Vec<u64> = self.selected_ids.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&ids);
        if self.needs_disk_cover_read(&ids) {
            let tracks: Vec<Track> = ids
                .iter()
                .filter_map(|id| self.track_index_by_id.get(id).map(|&idx| self.tracks[idx].clone()))
                .collect();
            self.pending_cover_history = Some((s.hist_cover_replace.to_string(), before));
            self.worker.send(WorkerCommand::ModifyCovers {
                tracks,
                op: CoverModifyOp::Append(art),
            });
            return;
        }
        for &id in &ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                let mut current = self.track_effective_covers(id).unwrap_or_default();
                current.push(art.clone());
                self.tracks[idx].cover_edit = CoverEdit::Modified(current);
            }
        }
        self.push_tag_history(s.hist_cover_replace, before, None);
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
    }

    pub fn remove_current_cover_from_selected(&mut self) {
        let s = self.strings();
        let ids: Vec<u64> = self.selected_ids.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        let remove_idx = self.selected_cover_idx;
        let before = self.capture_snapshots(&ids);
        if self.needs_disk_cover_read(&ids) {
            let tracks: Vec<Track> = ids
                .iter()
                .filter_map(|id| self.track_index_by_id.get(id).map(|&idx| self.tracks[idx].clone()))
                .collect();
            self.pending_cover_history = Some((s.hist_cover_remove.to_string(), before));
            self.selected_cover_idx = self.selected_cover_idx.saturating_sub(1);
            self.worker.send(WorkerCommand::ModifyCovers {
                tracks,
                op: CoverModifyOp::RemoveAt(remove_idx),
            });
            return;
        }
        for &id in &ids {
            if let Some(&idx) = self.track_index_by_id.get(&id) {
                let mut current = self.track_effective_covers(id).unwrap_or_default();
                if current.len() > 1 && remove_idx < current.len() {
                    current.remove(remove_idx);
                } else {
                    current.clear();
                }
                self.tracks[idx].cover_edit = CoverEdit::Modified(current);
            }
        }
        self.push_tag_history(s.hist_cover_remove, before, None);
        self.selected_cover_idx = self.selected_cover_idx.saturating_sub(1);
        self.cover_texture = None;
        self.editor_sync_needed = true;
        self.view_dirty = true;
    }

    pub fn set_selected_cover_kind(&mut self, cover_idx: usize, kind: CoverKind) {
        let s = self.strings();
        let ids: Vec<u64> = self.selected_ids.iter().copied().collect();
        if ids.is_empty() {
            return;
        }
        let before = self.capture_snapshots(&ids);
        if self.needs_disk_cover_read(&ids) {
            let tracks: Vec<Track> = ids
                .iter()
                .filter_map(|id| self.track_index_by_id.get(id).map(|&idx| self.tracks[idx].clone()))
                .collect();
            self.pending_cover_history = Some((s.hist_cover_replace.to_string(), before));
            self.worker.send(WorkerCommand::ModifyCovers {
                tracks,
                op: CoverModifyOp::SetKind { cover_idx, kind },
            });
            return;
        }
        for &id in &ids {
            if let Some(&idx) = self.track_index_by_id.get(&id)
                && let Some(mut current) = self.track_effective_covers(id)
                && let Some(art) = current.get_mut(cover_idx)
            {
                art.pic_type = kind;
                self.tracks[idx].cover_edit = CoverEdit::Modified(current);
            }
        }
        self.push_tag_history(s.hist_cover_replace, before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
    }

    pub fn copy_selected_cover(&mut self) {
        let s = self.strings();
        let Some(first_id) = self.selected_ids.iter().next().copied() else {
            return;
        };
        let covers = self.track_effective_covers(first_id).unwrap_or_default();
        let art = covers
            .get(self.selected_cover_idx)
            .or_else(|| covers.first());
        let Some(art) = art else {
            self.status_message = s.cover_none_to_export.to_string();
            return;
        };
        match copy_cover_to_clipboard(art) {
            Ok(()) => {
                self.status_message = "Cover copied to clipboard.".to_string();
            }
            Err(e) => {
                self.status_message = e;
            }
        }
    }

    pub fn paste_cover_to_selected(&mut self, append: bool) {
        if self.selected_ids.is_empty() {
            return;
        }
        match paste_cover_from_clipboard(CoverKind::Front) {
            Ok(art) => {
                if append {
                    self.append_cover_to_selected(art);
                } else {
                    self.apply_cover_to_selected(Some(art));
                }
                self.status_message = format!("{} (clipboard).", self.strings().cover_set_prefix);
            }
            Err(e) => {
                self.status_message = e;
            }
        }
    }

    pub fn track_effective_covers(&self, track_id: u64) -> Option<Vec<CoverArt>> {
        let &idx = self.track_index_by_id.get(&track_id)?;
        let track = &self.tracks[idx];
        match &track.cover_edit {
            CoverEdit::Modified(list) => Some(list.clone()),
            CoverEdit::Unchanged { cover_count: 0 } => Some(Vec::new()),
            CoverEdit::Unchanged { .. } => self.loaded_covers.get(&track_id).cloned(),
        }
    }

    pub fn export_selected_cover(&mut self) {
        let s = self.strings();
        let Some(first_id) = self.selected_ids.iter().next().copied() else {
            return;
        };
        let covers = self.track_effective_covers(first_id).unwrap_or_default();
        let Some(art) = covers
            .get(self.selected_cover_idx)
            .or_else(|| covers.first())
            .cloned()
        else {
            self.status_message = s.cover_none_to_export.to_string();
            return;
        };
        let ext = match art.mime_type.as_str() {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        if let Some(save_path) = rfd::FileDialog::new()
            .set_file_name(format!("cover.{ext}"))
            .save_file()
        {
            match std::fs::write(&save_path, art.data.as_ref()) {
                Ok(()) => {
                    self.status_message =
                        format!("{} {}", s.cover_saved_prefix, save_path.display());
                }
                Err(e) => {
                    self.status_message = format!("{} {e}", s.cover_export_err_prefix);
                }
            }
        }
    }

    pub fn preview_selected_internally(&mut self) {
        let s = self.strings();
        let target = self
            .visible_indices
            .iter()
            .map(|&i| &self.tracks[i])
            .find(|t| self.selected_ids.contains(&t.id))
            .cloned();

        if let Some(track) = target {
            let label = if track.current_tags.title.is_empty() {
                track.file_name.clone()
            } else if track.current_tags.artist.is_empty() {
                track.current_tags.title.clone()
            } else {
                format!("{} - {}", track.current_tags.artist, track.current_tags.title)
            };
            match self
                .player
                .play(&track.path, label.clone(), track.properties.duration_secs)
            {
                Ok(()) => {
                    self.status_message = format!("{} {label}", s.previewing_prefix);
                }
                Err(err) => {
                    self.status_message = err;
                }
            }
        }
    }

    pub fn open_selected_in_player(&mut self) {
        let s = self.strings();
        let target = self
            .visible_indices
            .iter()
            .map(|&i| &self.tracks[i])
            .find(|t| self.selected_ids.contains(&t.id));

        if let Some(track) = target {
            if let Err(e) = open::that(&track.path) {
                self.status_message = format!("{} {e}", s.open_player_err_prefix);
            } else {
                self.status_message = format!("{} {}", s.opened_player_prefix, track.file_name);
            }
        }
    }

    pub fn open_musicbrainz_dialog(&mut self) {
        self.dialogs.mb_provider = self.dialogs.mb_last_provider.clone();
        self.open_musicbrainz_dialog_mode(false);
    }

    pub fn open_online_cover_search(&mut self) {
        self.open_musicbrainz_dialog_mode(true);
    }

    pub fn open_tag_source(
        &mut self,
        provider: OnlineProvider,
        discogs_mode: Option<DiscogsSearchMode>,
    ) {
        self.dialogs.mb_provider = provider.clone();
        self.dialogs.mb_last_provider = provider;
        if let Some(m) = discogs_mode {
            self.dialogs.mb_discogs_mode = m;
        }
        self.open_musicbrainz_dialog_mode(false);
    }

    fn open_musicbrainz_dialog_mode(&mut self, cover_only: bool) {
        let targets = self.target_tracks_for_tool();
        let ids: Vec<Option<u64>> = targets.iter().map(|t| Some(t.id)).collect();
        let initial = targets.first().map(|first| {
            let secondary = if self.dialogs.mb_provider == OnlineProvider::Discogs {
                match self.dialogs.mb_discogs_mode {
                    DiscogsSearchMode::ArtistAlbum => first.current_tags.album.clone(),
                    DiscogsSearchMode::ArtistTitle => first.current_tags.title.clone(),
                    DiscogsSearchMode::ArtistYear => first.current_tags.year.clone(),
                    DiscogsSearchMode::ReleaseId => String::new(),
                }
            } else {
                first.current_tags.album.clone()
            };
            (first.current_tags.artist.clone(), secondary)
        });
        if let Some((artist, album)) = initial {
            self.dialogs.mb_artist_query = artist;
            self.dialogs.mb_album_query = album;
        }
        self.dialogs.mb_local_track_ids = ids;
        self.dialogs.mb_track_offset = 0;
        self.dialogs.mb_cover_preview_idx = 0;
        self.dialogs.mb_cover_only_mode = cover_only;
        self.dialogs.mb_cover_zoom_open = false;
        if cover_only {
            self.dialogs.mb_fetch_cover = true;
            self.dialogs.mb_apply_cover = true;
        }
        self.dialogs.mb_error = None;
        self.dialogs.web_sources = load_web_sources(None);
        self.dialogs.src_scripts = load_src_scripts(&default_websources_dir());
        self.dialogs.active = ActiveDialog::MusicBrainz;
    }

    pub fn open_manage_covers_dialog(&mut self) {
        let Some(&first_id) = self.selected_ids.iter().next() else {
            return;
        };
        let list = self.track_effective_covers(first_id).unwrap_or_else(|| {
            self.track_index_by_id
                .get(&first_id)
                .and_then(|&i| crate::core::io::read_covers_from_disk(&self.tracks[i].path).ok())
                .unwrap_or_default()
        });
        self.dialogs.manage_covers_list = list;
        self.dialogs.manage_covers_textures.clear();
        self.dialogs.active = ActiveDialog::ManageCovers;
    }

    pub fn open_extended_tags_dialog(&mut self) {
        let targets = self.target_tracks_for_tool();
        if targets.is_empty() {
            return;
        }
        let ids: Vec<u64> = targets.iter().map(|t| t.id).collect();
        self.load_extended_tags_for_ids(ids);
        self.dialogs.active = ActiveDialog::ExtendedTags;
    }

    pub fn load_extended_tags_for_ids(&mut self, ids: Vec<u64>) {
        let targets: Vec<&Track> = ids
            .iter()
            .filter_map(|id| self.track_index_by_id.get(id).map(|&i| &self.tracks[i]))
            .collect();
        if targets.is_empty() {
            return;
        }

        let mut all_keys: Vec<String> = Vec::new();
        for key in FieldKey::ALL {
            all_keys.push(key.upper_name().to_string());
        }
        for t in &targets {
            for k in t.current_tags.extra.keys() {
                if !all_keys.iter().any(|existing| existing == k) {
                    all_keys.push(k.clone());
                }
            }
        }

        let mut buffers = BTreeMap::new();
        let mut keep = HashMap::new();
        for name in all_keys {
            let first_val = targets[0].current_tags.get_any(&name);
            let same = targets
                .iter()
                .all(|t| t.current_tags.get_any(&name) == first_val);
            if same {
                buffers.insert(name.clone(), first_val);
                keep.insert(name, false);
            } else {
                buffers.insert(name.clone(), String::new());
                keep.insert(name, true);
            }
        }

        let first_lyrics = targets[0].current_tags.get_any("UNSYNCEDLYRICS");
        let lyrics_same = targets
            .iter()
            .all(|t| t.current_tags.get_any("UNSYNCEDLYRICS") == first_lyrics);

        let cover_lists: Vec<Vec<CoverArt>> = ids
            .iter()
            .map(|id| {
                self.track_effective_covers(*id).unwrap_or_else(|| {
                    self.track_index_by_id
                        .get(id)
                        .and_then(|&i| crate::core::io::read_covers_from_disk(&self.tracks[i].path).ok())
                        .unwrap_or_default()
                })
            })
            .collect();
        let first_covers = cover_lists.first().cloned().unwrap_or_default();
        let covers_same = cover_lists.iter().all(|c| c == &first_covers);

        self.dialogs.extended_header_title = if targets.len() == 1 {
            let t = targets[0];
            if t.tag_summary.is_empty() {
                format!("{} — {}", t.properties.format_name, t.file_name)
            } else {
                format!("{} ({}) — {}", t.properties.format_name, t.tag_summary, t.file_name)
            }
        } else {
            format!("{} file(s)", targets.len())
        };
        self.dialogs.extended_tab = 0;
        self.dialogs.extended_target_ids = ids;
        self.dialogs.extended_buffers = buffers;
        self.dialogs.extended_keep = keep;
        self.dialogs.extended_removed.clear();
        self.dialogs.extended_new_field.clear();
        self.dialogs.extended_new_value.clear();
        self.dialogs.extended_edit_popup_orig_key = None;
        self.dialogs.extended_edit_popup_name.clear();
        self.dialogs.extended_edit_popup_value.clear();
        self.dialogs.extended_lyrics = if lyrics_same {
            first_lyrics
        } else {
            String::new()
        };
        self.dialogs.extended_lyrics_keep = !lyrics_same;
        self.dialogs.extended_covers = first_covers;
        self.dialogs.extended_covers_keep = !covers_same;
        self.dialogs.extended_covers_dirty = false;
        self.dialogs.extended_cover_idx = 0;
        self.dialogs.extended_cover_textures.clear();
    }

    pub fn step_extended_tags_target(&mut self, delta: isize) {
        if self.visible_indices.is_empty() {
            return;
        }
        let anchor_id = self
            .dialogs
            .extended_target_ids
            .first()
            .copied()
            .unwrap_or_else(|| self.tracks[self.visible_indices[0]].id);
        let cur_vis = self
            .visible_indices
            .iter()
            .position(|&idx| self.tracks[idx].id == anchor_id)
            .unwrap_or(0);
        let next_vis = if delta >= 0 {
            (cur_vis + delta as usize).min(self.visible_indices.len() - 1)
        } else {
            cur_vis.saturating_sub((-delta) as usize)
        };
        let next_id = self.tracks[self.visible_indices[next_vis]].id;
        self.selected_ids.clear();
        self.selected_ids.insert(next_id);
        self.selection_anchor_vis_idx = Some(next_vis);
        self.scroll_to_vis_idx = Some(next_vis);
        self.editor_sync_needed = true;
        self.load_extended_tags_for_ids(vec![next_id]);
    }

    pub fn strip_all_tags_selected(&mut self) {
        let ids: Vec<u64> = self
            .target_tracks_for_tool()
            .iter()
            .map(|t| t.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        self.pending_strip_ids = ids;
        self.dialogs.active = ActiveDialog::ConfirmStripTags;
    }

    pub fn confirm_strip_all_tags(&mut self) {
        let ids = std::mem::take(&mut self.pending_strip_ids);
        self.dialogs.active = ActiveDialog::None;
        let jobs: Vec<(u64, PathBuf)> = ids
            .iter()
            .filter_map(|id| {
                self.track_index_by_id
                    .get(id)
                    .map(|&idx| (*id, self.tracks[idx].path.clone()))
            })
            .collect();
        if jobs.is_empty() {
            return;
        }
        self.status_message = format!("Stripping tags from {} file(s)...", jobs.len());
        self.worker.send(WorkerCommand::StripAllTags { jobs });
    }

    pub fn copy_or_move_selected(&mut self, copy_only: bool) {
        let targets = self.target_tracks_for_tool();
        let jobs: Vec<(u64, PathBuf)> = targets.iter().map(|t| (t.id, t.path.clone())).collect();
        if jobs.is_empty() {
            return;
        }
        let mut dlg = rfd::FileDialog::new();
        if let Some(last) = &self.settings.last_folder {
            let p = PathBuf::from(last);
            if p.exists() {
                dlg = dlg.set_directory(p);
            }
        }
        if let Some(dest_dir) = dlg.pick_folder() {
            self.worker.send(WorkerCommand::CopyOrMoveTracks {
                jobs,
                dest_dir,
                copy_only,
            });
        }
    }

    pub fn request_delete_selected(&mut self) {
        let ids: Vec<u64> = self.selected_tracks_in_display_order().iter().map(|t| t.id).collect();
        if ids.is_empty() {
            return;
        }
        self.pending_delete_ids = ids;
        self.dialogs.active = ActiveDialog::ConfirmDelete;
    }

    pub fn confirm_delete_tracks(&mut self) {
        let jobs: Vec<(u64, PathBuf)> = self
            .pending_delete_ids
            .iter()
            .filter_map(|id| {
                self.track_index_by_id
                    .get(id)
                    .map(|&idx| (*id, self.tracks[idx].path.clone()))
            })
            .collect();
        self.pending_delete_ids.clear();
        self.dialogs.active = ActiveDialog::None;
        if !jobs.is_empty() {
            self.worker.send(WorkerCommand::DeleteTracks { jobs });
        }
    }

    pub fn selected_tracks_in_display_order(&self) -> Vec<&Track> {
        self.visible_indices
            .iter()
            .filter_map(|&idx| {
                let t = &self.tracks[idx];
                self.selected_ids.contains(&t.id).then_some(t)
            })
            .collect()
    }

    pub fn target_tracks_for_tool(&self) -> Vec<&Track> {
        let sel = self.selected_tracks_in_display_order();
        if !sel.is_empty() {
            sel
        } else {
            self.visible_indices.iter().map(|&i| &self.tracks[i]).collect()
        }
    }

    pub fn dirty_count(&self) -> usize {
        self.tracks.iter().filter(|t| t.is_dirty()).count()
    }

    pub fn on_selection_changed(&mut self, prev_selected: &HashSet<u64>) {
        if !self.settings.auto_save_on_selection_change || self.worker_status.saving {
            return;
        }
        let left_dirty: Vec<Track> = prev_selected
            .iter()
            .filter(|id| !self.selected_ids.contains(id))
            .filter_map(|id| self.track_index_by_id.get(id).map(|&i| &self.tracks[i]))
            .filter(|t| t.is_dirty())
            .cloned()
            .collect();
        if !left_dirty.is_empty() {
            self.dispatch_save_tracks(left_dirty);
        }
    }

    pub fn refresh_visible_view(&mut self) {
        let focused_id = self
            .selection_anchor_vis_idx
            .and_then(|vis| self.visible_indices.get(vis))
            .map(|&t_idx| self.tracks[t_idx].id)
            .or_else(|| self.selected_ids.iter().next().copied());
        let compiled = if self.settings.show_filter_bar {
            CompiledFilter::parse(&self.filter_query)
        } else {
            CompiledFilter::parse("")
        };
        let only_dirty = self.settings.show_only_dirty;
        let mut indices: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| compiled.matches(t, only_dirty))
            .map(|(i, _)| i)
            .collect();

        if !self.worker_status.scanning && !self.manual_order_mode {
            let stack = &self.sort_stack;
            let defs = &self.settings.column_defs;
            let tracks = &self.tracks;
            let natural = self.settings.natural_sorting;
            indices.sort_by(|&a, &b| {
                compare_tracks_multi_with_options(&tracks[a], &tracks[b], stack, defs, natural)
            });
            self.sort_needed = false;
        }

        if let Some(fid) = focused_id
            && indices != self.visible_indices
            && let Some(new_vis) = indices.iter().position(|&ti| self.tracks[ti].id == fid)
        {
            self.selection_anchor_vis_idx = Some(new_vis);
            if self.scroll_to_vis_idx.is_none() {
                self.scroll_to_vis_idx = Some(new_vis);
            }
        }

        self.visible_indices = indices;
        self.view_dirty = false;
    }

    fn rebuild_track_index(&mut self) {
        self.track_index_by_id.clear();
        for (i, t) in self.tracks.iter().enumerate() {
            self.track_index_by_id.insert(t.id, i);
        }
    }

    pub fn push_sort_column(&mut self, col: &ColumnDef, multi_shift: bool) {
        self.manual_order_mode = false;
        if multi_shift {
            if let Some(existing) = self.sort_stack.iter_mut().find(|s| s.column_id == col.id) {
                existing.ascending = !existing.ascending;
            } else {
                self.sort_stack.push(SortColumnSpec {
                    column_id: col.id.clone(),
                    builtin: col.builtin_id,
                    sort_pattern: col.sort_pattern.clone(),
                    numeric: col.numeric_sort,
                    ascending: true,
                });
            }
        } else if self.sort_stack.len() == 1 && self.sort_stack[0].column_id == col.id {
            self.sort_stack[0].ascending = !self.sort_stack[0].ascending;
        } else {
            self.sort_stack = vec![SortColumnSpec {
                column_id: col.id.clone(),
                builtin: col.builtin_id,
                sort_pattern: col.sort_pattern.clone(),
                numeric: col.numeric_sort,
                ascending: true,
            }];
        }
        self.view_dirty = true;
        self.sort_needed = true;
    }

    pub fn invert_selection(&mut self) {
        let prev = std::mem::take(&mut self.selected_ids);
        for &idx in &self.visible_indices {
            let id = self.tracks[idx].id;
            if !prev.contains(&id) {
                self.selected_ids.insert(id);
            }
        }
        self.editor_sync_needed = true;
    }

    pub fn unselect_all(&mut self) {
        self.selected_ids.clear();
        self.selection_anchor_vis_idx = None;
        self.editor_sync_needed = true;
    }

    pub fn remove_selected_from_list(&mut self) {
        if self.selected_ids.is_empty() {
            return;
        }
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.tracks.len());
        for (idx, t) in self.tracks.drain(..).enumerate() {
            if self.selected_ids.contains(&t.id) {
                removed.push((idx, t));
            } else {
                kept.push(t);
            }
        }
        self.tracks = kept;
        let count = removed.len();
        if count > 0 {
            self.removed_undo_stack.push(removed);
            if self.removed_undo_stack.len() > 25 {
                self.removed_undo_stack.remove(0);
            }
        }
        self.selected_ids.clear();
        self.selection_anchor_vis_idx = None;
        self.rebuild_track_index();
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.status_message = format!("Removed {count} file(s) from workspace list.");
    }

    pub fn undo_remove_from_list(&mut self) {
        let Some(entries) = self.removed_undo_stack.pop() else {
            return;
        };
        let count = entries.len();
        self.selected_ids.clear();
        for (idx, track) in entries {
            self.selected_ids.insert(track.id);
            let pos = idx.min(self.tracks.len());
            self.tracks.insert(pos, track);
        }
        self.rebuild_track_index();
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.status_message = format!("Restored {count} file(s) to workspace list.");
    }

    fn enter_manual_order_mode(&mut self) {
        if self.manual_order_mode {
            return;
        }
        let vis_set: HashSet<usize> = self.visible_indices.iter().copied().collect();
        let mut reordered = Vec::with_capacity(self.tracks.len());
        let mut placeholders: Vec<Option<Track>> = self.tracks.drain(..).map(Some).collect();
        for &idx in &self.visible_indices {
            if let Some(t) = placeholders[idx].take() {
                reordered.push(t);
            }
        }
        for (idx, slot) in placeholders.into_iter().enumerate() {
            if !vis_set.contains(&idx)
                && let Some(t) = slot
            {
                reordered.push(t);
            }
        }
        self.tracks = reordered;
        self.rebuild_track_index();
        self.manual_order_mode = true;
        self.refresh_visible_view();
    }

    pub fn move_selected_rows(&mut self, delta: isize) {
        if self.selected_ids.is_empty() || self.visible_indices.is_empty() || delta == 0 {
            return;
        }
        self.enter_manual_order_mode();
        let len = self.visible_indices.len();
        let mut moved = false;
        let mut first_moved_vis = None;

        if delta < 0 {
            for v in 1..len {
                let a = self.visible_indices[v - 1];
                let b = self.visible_indices[v];
                let a_sel = self.selected_ids.contains(&self.tracks[a].id);
                let b_sel = self.selected_ids.contains(&self.tracks[b].id);
                if b_sel && !a_sel {
                    self.tracks.swap(a, b);
                    moved = true;
                    if first_moved_vis.is_none() {
                        first_moved_vis = Some(v - 1);
                    }
                }
            }
        } else {
            for v in (0..len.saturating_sub(1)).rev() {
                let a = self.visible_indices[v];
                let b = self.visible_indices[v + 1];
                let a_sel = self.selected_ids.contains(&self.tracks[a].id);
                let b_sel = self.selected_ids.contains(&self.tracks[b].id);
                if a_sel && !b_sel {
                    self.tracks.swap(a, b);
                    moved = true;
                    first_moved_vis = Some(v + 1);
                }
            }
        }

        if moved {
            self.rebuild_track_index();
            if let Some(vis) = first_moved_vis {
                self.selection_anchor_vis_idx = Some(vis);
                self.scroll_to_vis_idx = Some(vis);
            }
        }
    }

    pub fn move_selected_to_bottom(&mut self) {
        if self.selected_ids.is_empty() || self.visible_indices.is_empty() {
            return;
        }
        self.enter_manual_order_mode();
        let vis = self.visible_indices.clone();
        let mut unselected = Vec::new();
        let mut selected = Vec::new();
        let mut slots: Vec<Option<Track>> = self.tracks.drain(..).map(Some).collect();
        for &idx in &vis {
            if let Some(t) = slots[idx].take() {
                if self.selected_ids.contains(&t.id) {
                    selected.push(t);
                } else {
                    unselected.push(t);
                }
            }
        }
        let mut ordered = unselected;
        ordered.extend(selected);
        let mut ord_iter = ordered.into_iter();
        for &idx in &vis {
            slots[idx] = ord_iter.next();
        }
        self.tracks = slots.into_iter().flatten().collect();
        self.rebuild_track_index();
        self.scroll_to_vis_idx = Some(self.visible_indices.len().saturating_sub(1));
    }

    pub fn ensure_selected_covers_loaded(&mut self) {
        let mut queued = 0usize;
        for &id in self.selected_ids.iter().take(32) {
            let Some(&idx) = self.track_index_by_id.get(&id) else {
                continue;
            };
            let track = &self.tracks[idx];
            if let CoverEdit::Unchanged { cover_count } = track.cover_edit
                && cover_count > 0
                && !self.loaded_covers.contains_key(&id)
                && !self.pending_cover_loads.contains(&id)
            {
                self.pending_cover_loads.insert(id);
                self.worker.send(WorkerCommand::LoadCovers {
                    track_id: id,
                    path: track.path.clone(),
                });
                queued += 1;
                if queued >= 8 {
                    break;
                }
            }
        }
    }

    pub fn summarize_selected_cover(&self) -> MultiCoverSummary {
        if self.selected_ids.is_empty() {
            return MultiCoverSummary::Empty;
        }
        let mut has_any = false;
        let mut has_none = false;
        let mut sample_arts: Option<Vec<CoverArt>> = None;
        let mut has_unloaded_disk_cover = false;

        for &id in &self.selected_ids {
            let Some(&idx) = self.track_index_by_id.get(&id) else {
                continue;
            };
            let track = &self.tracks[idx];
            match &track.cover_edit {
                CoverEdit::Modified(list) if list.is_empty() => {
                    has_none = true;
                    if has_any {
                        return MultiCoverSummary::Mixed;
                    }
                }
                CoverEdit::Modified(list) => {
                    has_any = true;
                    if has_none {
                        return MultiCoverSummary::Mixed;
                    }
                    if let Some(prev) = &sample_arts {
                        if prev != list {
                            return MultiCoverSummary::Mixed;
                        }
                    } else if has_unloaded_disk_cover {
                        return MultiCoverSummary::Mixed;
                    } else {
                        sample_arts = Some(list.clone());
                    }
                }
                CoverEdit::Unchanged { cover_count: 0 } => {
                    has_none = true;
                    if has_any {
                        return MultiCoverSummary::Mixed;
                    }
                }
                CoverEdit::Unchanged { .. } => {
                    has_any = true;
                    if has_none {
                        return MultiCoverSummary::Mixed;
                    }
                    if let Some(list) = self.loaded_covers.get(&id) {
                        if list.is_empty() {
                            has_none = true;
                            if sample_arts.is_some() {
                                return MultiCoverSummary::Mixed;
                            }
                        } else if let Some(prev) = &sample_arts {
                            if prev != list {
                                return MultiCoverSummary::Mixed;
                            }
                        } else {
                            sample_arts = Some(list.clone());
                        }
                    } else {
                        has_unloaded_disk_cover = true;
                    }
                }
            }
        }

        if has_any && has_none {
            return MultiCoverSummary::Mixed;
        }
        if has_unloaded_disk_cover {
            MultiCoverSummary::SingleOnDisk
        } else if let Some(arts) = sample_arts {
            MultiCoverSummary::SingleLoaded(arts)
        } else {
            MultiCoverSummary::None
        }
    }

    pub fn start_inline_edit(&mut self, track_id: u64, field_name: &str) {
        if let Some(&idx) = self.track_index_by_id.get(&track_id) {
            let norm = field_name.trim().to_ascii_uppercase();
            let buffer = if norm == "_FILENAME" {
                self.tracks[idx].file_name.clone()
            } else {
                self.tracks[idx].current_tags.get_any(&norm)
            };
            self.inline_edit = Some(InlineCellEdit {
                track_id,
                buffer,
                field_name: norm,
                just_started: true,
            });
        }
    }

    pub fn commit_inline_edit(&mut self) {
        let Some(edit) = self.inline_edit.take() else {
            return;
        };
        let s = self.strings();
        if edit.field_name == "_FILENAME" {
            if let Some(&idx) = self.track_index_by_id.get(&edit.track_id) {
                let mut new_name = edit.buffer.trim().to_string();
                if new_name.is_empty() {
                    return;
                }
                if Path::new(&new_name).extension().is_none()
                    && let Some(orig_ext) = self.tracks[idx].path.extension().and_then(|e| e.to_str())
                {
                    new_name.push('.');
                    new_name.push_str(orig_ext);
                }
                if new_name != self.tracks[idx].file_name {
                    self.worker_status.renaming = true;
                    self.worker.send(WorkerCommand::RenameTracks {
                        jobs: vec![(edit.track_id, self.tracks[idx].path.clone(), new_name)],
                        prune_empty_dirs: false,
                        move_companion_files: false,
                    });
                }
            }
            return;
        }
        let before = self.capture_snapshots(&[edit.track_id]);
        if let Some(&idx) = self.track_index_by_id.get(&edit.track_id) {
            self.tracks[idx]
                .current_tags
                .set_any(&edit.field_name, edit.buffer);
        }
        let label = FieldKey::from_name(&edit.field_name)
            .map(|k| s.field_label(k).to_string())
            .unwrap_or_else(|| edit.field_name.clone());
        self.push_tag_history(format!("{label} {}", s.hist_edit_suffix), before, None);
        self.editor_sync_needed = true;
        self.view_dirty = true;
        self.sort_needed = true;
        self.maybe_auto_save();
    }

    fn process_worker_events(&mut self, ctx: &egui::Context) {
        let s = self.strings();
        while let Some(ev) = self.worker.try_recv() {
            match ev {
                WorkerEvent::ScanStarted { total_files, append } => {
                    if !append {
                        self.tracks.clear();
                        self.track_index_by_id.clear();
                        self.visible_indices.clear();
                        self.selected_ids.clear();
                        self.selection_anchor_vis_idx = None;
                        self.loaded_covers.clear();
                        self.pending_cover_loads.clear();
                        self.cover_texture = None;
                        self.history.clear();
                        self.removed_undo_stack.clear();
                        self.inline_edit = None;
                        self.scan_error_log.clear();
                        self.editor_sync_needed = true;
                    }
                    self.worker_status.scanning = true;
                    self.worker_status.scan_done = 0;
                    self.worker_status.scan_total = total_files;
                    self.worker_status.scan_errors = 0;
                    self.status_message = format!("{total_files} {}", s.scan_starting_suffix);
                }
                WorkerEvent::ScanBatch {
                    tracks,
                    scanned,
                    total,
                    errors,
                } => {
                    let start_idx = self.tracks.len();
                    let compiled = if self.settings.show_filter_bar {
                        CompiledFilter::parse(&self.filter_query)
                    } else {
                        CompiledFilter::parse("")
                    };
                    let only_dirty = self.settings.show_only_dirty;
                    for (offset, t) in tracks.into_iter().enumerate() {
                        let global_idx = start_idx + offset;
                        self.track_index_by_id.insert(t.id, global_idx);
                        if compiled.matches(&t, only_dirty) {
                            self.visible_indices.push(global_idx);
                        }
                        self.tracks.push(t);
                    }
                    self.worker_status.scan_done = scanned;
                    self.worker_status.scan_total = total;
                    self.worker_status.scan_errors += errors.len();
                    self.scan_error_log.extend(errors);
                }
                WorkerEvent::ScanFinished {
                    total,
                    errors,
                    cancelled,
                } => {
                    self.worker_status.scanning = false;
                    self.view_dirty = true;
                    self.sort_needed = true;
                    self.status_message = if cancelled {
                        format!(
                            "{} ({total} {}).",
                            s.scan_cancelled_fmt_prefix, s.editor_files_word
                        )
                    } else if errors > 0 {
                        format!(
                            "{}: {} {}, {} {}.",
                            s.scan_done_errors_prefix,
                            self.tracks.len(),
                            s.status_tracks.to_lowercase(),
                            errors,
                            s.status_errors.to_lowercase()
                        )
                    } else {
                        format!(
                            "{}: {} {}.",
                            s.scan_done_prefix,
                            self.tracks.len(),
                            s.status_tracks.to_lowercase()
                        )
                    };
                }
                WorkerEvent::SaveProgress { done, total } => {
                    self.worker_status.save_done = done;
                    self.worker_status.save_total = total;
                }
                WorkerEvent::TrackSaved { track_id } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].mark_saved();
                        self.loaded_covers.remove(&track_id);
                    }
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                }
                WorkerEvent::TrackSaveError { track_id, error } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].last_error = Some(error);
                    }
                }
                WorkerEvent::SaveFinished { saved, failed } => {
                    self.worker_status.saving = false;
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                    self.status_message = if failed == 0 {
                        format!("{saved} {}", s.save_done_ok_suffix)
                    } else {
                        format!("{saved} {} {failed} failed.", s.save_done_err_mid)
                    };
                    if self.pending_close_after_save {
                        self.pending_close_after_save = false;
                        if failed == 0 {
                            self.allow_close = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
                WorkerEvent::TrackRenamed {
                    track_id,
                    old_path: _,
                    new_path,
                } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].update_path(new_path);
                        self.tracks[idx].last_error = None;
                    }
                    self.view_dirty = true;
                    self.sort_needed = true;
                }
                WorkerEvent::TrackRenameError { track_id, error } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].last_error = Some(error);
                    }
                }
                WorkerEvent::RenameFinished {
                    renamed,
                    failed,
                    moves,
                    record_history,
                    label,
                } => {
                    self.worker_status.renaming = false;
                    if record_history && !moves.is_empty() {
                        self.history.push(HistoryEntry {
                            label,
                            payload: HistoryPayload::Rename { moves },
                            coalesce_tag: None,
                        });
                    }
                    self.view_dirty = true;
                    self.sort_needed = true;
                    self.status_message = if failed == 0 {
                        format!("{renamed} {}", s.rename_done_ok_suffix)
                    } else {
                        format!("{renamed} {} {failed} failed.", s.rename_done_err_mid)
                    };
                }
                WorkerEvent::DirectoryRenamed { old_dir, new_dir } => {
                    let mut moves = Vec::new();
                    for tr in &mut self.tracks {
                        if let Ok(rel) = tr.path.strip_prefix(&old_dir) {
                            let old_p = tr.path.clone();
                            let new_p = new_dir.join(rel);
                            tr.update_path(new_p.clone());
                            moves.push((tr.id, old_p, new_p));
                        }
                    }
                    if !moves.is_empty() {
                        self.history.push(HistoryEntry {
                            label: "Format _DIRECTORY".to_string(),
                            payload: HistoryPayload::Rename { moves },
                            coalesce_tag: None,
                        });
                    }
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                    self.sort_needed = true;
                }
                WorkerEvent::DirectoryRenameFinished { renamed, failed } => {
                    self.worker_status.renaming = false;
                    self.status_message = if failed == 0 {
                        format!("Renamed {renamed} folder(s).")
                    } else {
                        format!("Renamed {renamed} folder(s), {failed} failed.")
                    };
                }
                WorkerEvent::CoversLoaded { track_id, covers } => {
                    self.pending_cover_loads.remove(&track_id);
                    if let Ok(list) = covers {
                        self.loaded_covers.insert(track_id, list);
                    }
                    self.cover_texture = None;
                }
                WorkerEvent::CoverBatchTrackUpdated { track_id, covers } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].cover_edit = CoverEdit::Modified(covers);
                    }
                    self.cover_texture = None;
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                }
                WorkerEvent::CoverBatchFinished {
                    processed,
                    failed,
                    summary,
                } => {
                    if let Some((label, before)) = self.pending_cover_history.take() {
                        self.push_tag_history(label, before, None);
                    }
                    self.status_message = if failed == 0 {
                        format!("{summary}: {processed} track(s).")
                    } else {
                        format!("{summary}: {processed} ok, {failed} failed.")
                    };
                }
                WorkerEvent::TagsStripped {
                    track_id,
                    tag_summary,
                } => {
                    if let Some(&idx) = self.track_index_by_id.get(&track_id) {
                        self.tracks[idx].original_tags.clear_all();
                        self.tracks[idx].current_tags.clear_all();
                        self.tracks[idx].original_cover_count = 0;
                        self.tracks[idx].cover_edit = CoverEdit::Unchanged { cover_count: 0 };
                        self.tracks[idx].tag_summary = tag_summary;
                        self.loaded_covers.remove(&track_id);
                    }
                    self.cover_texture = None;
                    self.editor_sync_needed = true;
                    self.view_dirty = true;
                    self.sort_needed = true;
                }
                WorkerEvent::StripFinished { stripped, failed } => {
                    self.status_message = if failed == 0 {
                        format!("Stripped tags from {stripped} file(s).")
                    } else {
                        format!("Stripped {stripped} file(s), {failed} failed.")
                    };
                }
                WorkerEvent::FlacOptimized {
                    optimized,
                    skipped,
                    failed,
                } => {
                    self.status_message = format!(
                        "Optimize FLAC: {optimized} optimized, {skipped} already optimal, {failed} failed."
                    );
                }
                WorkerEvent::TracksDeleted {
                    deleted_ids,
                    failed,
                } => {
                    let del_set: HashSet<u64> = deleted_ids.iter().copied().collect();
                    if !del_set.is_empty() {
                        self.tracks.retain(|t| !del_set.contains(&t.id));
                        self.track_index_by_id.clear();
                        for (i, t) in self.tracks.iter().enumerate() {
                            self.track_index_by_id.insert(t.id, i);
                        }
                        self.selected_ids.retain(|id| !del_set.contains(id));
                        for id in &del_set {
                            self.loaded_covers.remove(id);
                            self.pending_cover_loads.remove(id);
                        }
                        self.cover_texture = None;
                        self.editor_sync_needed = true;
                        self.view_dirty = true;
                        self.sort_needed = true;
                    }
                    self.status_message = if failed == 0 {
                        format!("Deleted {} file(s) from disk.", deleted_ids.len())
                    } else {
                        format!("Deleted {}, {failed} failed.", deleted_ids.len())
                    };
                }
                WorkerEvent::TracksCopied {
                    copied,
                    failed,
                    dest_dir,
                } => {
                    self.status_message = if failed == 0 {
                        format!("Copied {copied} file(s) to {}.", dest_dir.display())
                    } else {
                        format!("Copied {copied}, {failed} failed.")
                    };
                }
                WorkerEvent::OnlineSearchResult(res) => {
                    self.dialogs.mb_loading = false;
                    match res {
                        Ok(list) => {
                            self.dialogs.mb_results = list;
                            self.dialogs.mb_error = None;
                        }
                        Err(e) => {
                            self.dialogs.mb_error = Some(e);
                        }
                    }
                }
                WorkerEvent::OnlineReleaseResult { detail, covers } => {
                    self.dialogs.mb_loading = false;
                    match *detail {
                        Ok(d) => {
                            self.dialogs.mb_selected_detail = Some(d);
                            self.dialogs.mb_covers =
                                covers.and_then(|c| c.ok()).unwrap_or_default();
                            self.dialogs.mb_error = None;
                        }
                        Err(e) => {
                            self.dialogs.mb_error = Some(e);
                        }
                    }
                }
                WorkerEvent::LibraryStatsUpdated { stats, message } => {
                    self.dialogs.library_stats = Some(stats);
                    if let Some(msg) = message {
                        self.status_message = msg;
                    }
                }
            }
        }
    }

    fn handle_shortcuts_and_dnd(&mut self, ctx: &egui::Context) {
        let wants_kb = ctx.egui_wants_keyboard_input();
        let no_dialog = self.dialogs.active == ActiveDialog::None;

        let (
            ctrl_s,
            ctrl_shift_s,
            ctrl_o,
            ctrl_shift_o,
            ctrl_n,
            ctrl_q,
            ctrl_f,
            ctrl_a,
            ctrl_shift_a,
            ctrl_u,
            ctrl_z,
            ctrl_y,
            ctrl_e,
            ctrl_i,
            ctrl_k,
            ctrl_shift_p,
            ctrl_shift_c,
            ctrl_shift_x,
            ctrl_shift_v,
            alt_1,
            alt_2,
            alt_3,
            alt_4,
            alt_5,
            alt_6,
            alt_shift_6,
            alt_t,
            alt_up,
            alt_down,
            alt_pgdn,
            f2_key,
            f3_key,
            f5_key,
            del_key,
            ctrl_num,
            dropped,
            drop_pos,
        ) = ctx.input(|i| {
            let ctrl_s = i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::S);
            let ctrl_shift_s =
                i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::S);
            let ctrl_o = i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::O);
            let ctrl_shift_o =
                i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::O);
            let ctrl_n = i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::N);
            let ctrl_q = i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Q);
            let ctrl_f = i.modifiers.command && i.key_pressed(egui::Key::F);
            let ctrl_e = i.modifiers.command && i.key_pressed(egui::Key::E);
            let ctrl_i = i.modifiers.command && i.key_pressed(egui::Key::I);
            let ctrl_k = i.modifiers.command && i.key_pressed(egui::Key::K);
            let ctrl_shift_p =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::P);
            let ctrl_shift_c =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::C);
            let ctrl_shift_x =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::X);
            let ctrl_shift_v =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::V);
            let ctrl_a =
                !wants_kb && i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::A);
            let ctrl_shift_a =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::A);
            let ctrl_u =
                !wants_kb && i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::U);
            let ctrl_z =
                !wants_kb && i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z);
            let ctrl_y = !wants_kb
                && i.modifiers.command
                && (i.key_pressed(egui::Key::Y)
                    || (i.modifiers.shift && i.key_pressed(egui::Key::Z)));
            let alt_1 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num1);
            let alt_2 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num2);
            let alt_3 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num3);
            let alt_4 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num4);
            let alt_5 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num5);
            let alt_6 = !wants_kb
                && i.modifiers.alt
                && !i.modifiers.shift
                && i.key_pressed(egui::Key::Num6);
            let alt_shift_6 = !wants_kb
                && i.modifiers.alt
                && i.modifiers.shift
                && i.key_pressed(egui::Key::Num6);
            let alt_t = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::T);
            let alt_up = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::ArrowUp);
            let alt_down = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::ArrowDown);
            let alt_pgdn = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::PageDown);
            let f2_key = !wants_kb && i.key_pressed(egui::Key::F2);
            let f3_key = no_dialog && self.inline_edit.is_none() && i.key_pressed(egui::Key::F3);
            let f5_key = i.key_pressed(egui::Key::F5);
            let del_key =
                !wants_kb && no_dialog && self.inline_edit.is_none() && i.key_pressed(egui::Key::Delete);
            let ctrl_num = if !wants_kb && i.modifiers.command && !i.modifiers.shift && !i.modifiers.alt {
                if i.key_pressed(egui::Key::Num1) { Some(0usize) }
                else if i.key_pressed(egui::Key::Num2) { Some(1) }
                else if i.key_pressed(egui::Key::Num3) { Some(2) }
                else if i.key_pressed(egui::Key::Num4) { Some(3) }
                else if i.key_pressed(egui::Key::Num5) { Some(4) }
                else if i.key_pressed(egui::Key::Num6) { Some(5) }
                else if i.key_pressed(egui::Key::Num7) { Some(6) }
                else if i.key_pressed(egui::Key::Num8) { Some(7) }
                else if i.key_pressed(egui::Key::Num9) { Some(8) }
                else if i.key_pressed(egui::Key::Num0) { Some(9) }
                else { None }
            } else {
                None
            };
            let dropped: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect();
            let drop_pos = i.pointer.latest_pos();
            (
                ctrl_s,
                ctrl_shift_s,
                ctrl_o,
                ctrl_shift_o,
                ctrl_n,
                ctrl_q,
                ctrl_f,
                ctrl_a,
                ctrl_shift_a,
                ctrl_u,
                ctrl_z,
                ctrl_y,
                ctrl_e,
                ctrl_i,
                ctrl_k,
                ctrl_shift_p,
                ctrl_shift_c,
                ctrl_shift_x,
                ctrl_shift_v,
                alt_1,
                alt_2,
                alt_3,
                alt_4,
                alt_5,
                alt_6,
                alt_shift_6,
                alt_t,
                alt_up,
                alt_down,
                alt_pgdn,
                f2_key,
                f3_key,
                f5_key,
                del_key,
                ctrl_num,
                dropped,
                drop_pos,
            )
        });

        if ctrl_s {
            self.save_dirty_tracks(false);
        }
        if ctrl_shift_s {
            self.force_rewrite_selected_tracks();
        }
        if ctrl_o || ctrl_n {
            self.open_folder_dialog(false);
        }
        if ctrl_q {
            self.settings.show_tag_panel = !self.settings.show_tag_panel;
        }
        if ctrl_shift_o {
            self.dialogs.active = ActiveDialog::Options;
        }
        if ctrl_f {
            self.settings.show_filter_bar = true;
            self.filter_focus_requested = true;
        }
        if f3_key {
            self.settings.show_filter_bar = !self.settings.show_filter_bar;
            if self.settings.show_filter_bar {
                self.filter_focus_requested = true;
            }
            self.view_dirty = true;
        }
        if ctrl_e {
            self.dialogs.active = ActiveDialog::Export;
        }
        if ctrl_i {
            self.open_musicbrainz_dialog();
        }
        if ctrl_k {
            self.dialogs.active = ActiveDialog::TrackNumbering;
        }
        if ctrl_shift_p {
            self.batch_generate_playlists_selected();
        }
        if let Some(tool_idx) = ctrl_num {
            self.launch_external_tool(tool_idx);
        }
        if ctrl_shift_c {
            self.copy_tags_selected();
        }
        if ctrl_shift_x {
            self.cut_tags_selected();
        }
        if ctrl_shift_v {
            self.paste_tags_selected();
        }
        if alt_1 {
            self.dialogs.active = ActiveDialog::TagToFilename;
        }
        if alt_2 {
            self.dialogs.active = ActiveDialog::FilenameToTag;
        }
        if alt_3 {
            self.dialogs.active = ActiveDialog::FilenameToFilename;
        }
        if alt_4 {
            self.dialogs.active = ActiveDialog::TextToTag;
        }
        if alt_5 {
            self.dialogs.active = ActiveDialog::TagToTag;
        }
        if alt_6 {
            self.dialogs.batch_error = None;
            self.dialogs.batch_tab = BatchTab::Groups;
            self.dialogs.active = ActiveDialog::BatchActions;
        }
        if alt_shift_6 {
            self.dialogs.batch_error = None;
            if self.dialogs.batch_tab == BatchTab::Groups {
                self.dialogs.batch_tab = BatchTab::Case;
            }
            self.dialogs.active = ActiveDialog::QuickAction;
        }
        if alt_t {
            self.open_extended_tags_dialog();
        }
        if alt_up {
            self.move_selected_rows(-1);
        }
        if alt_down {
            self.move_selected_rows(1);
        }
        if alt_pgdn {
            self.move_selected_to_bottom();
        }
        if f5_key {
            self.refresh_workspace();
        }
        if ctrl_z {
            self.undo();
        }
        if ctrl_y {
            self.redo();
        }
        if del_key {
            self.remove_selected_from_list();
        }
        if f2_key
            && self.inline_edit.is_none()
            && let Some(first) = self.selected_tracks_in_display_order().first()
        {
            let id = first.id;
            let field = self.last_clicked_edit_field.clone();
            self.start_inline_edit(id, &field);
        }
        if ctrl_a {
            self.selected_ids.clear();
            for &idx in &self.visible_indices {
                self.selected_ids.insert(self.tracks[idx].id);
            }
            self.editor_sync_needed = true;
        }
        if ctrl_shift_a {
            self.invert_selection();
        }
        if ctrl_u {
            self.unselect_all();
        }
        if !dropped.is_empty() {
            let over_cover = match (self.cover_drop_rect, drop_pos) {
                (Some(r), Some(pos)) => r.contains(pos),
                _ => false,
            };
            let is_single_image = dropped.len() == 1
                && dropped[0]
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| {
                        matches!(
                            e.to_ascii_lowercase().as_str(),
                            "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif"
                        )
                    });
            if over_cover && is_single_image && !self.selected_ids.is_empty() {
                let append = ctx.input(|i| i.modifiers.shift);
                self.apply_cover_from_image_path(&dropped[0], CoverKind::Front, append);
            } else {
                let append = ctx.input(|i| i.modifiers.shift);
                self.scan_paths(dropped, append);
            }
        }
    }

    fn handle_close_guard(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && !self.allow_close && self.dirty_count() > 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialogs.active = ActiveDialog::ConfirmClose;
        }
    }
}

pub fn split_command_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token {
                    args.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            c => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        args.push(cur);
    }
    args
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let pref = match mode {
        ThemeMode::Dark => egui::ThemePreference::Dark,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::System => egui::ThemePreference::System,
    };
    ctx.set_theme(pref);

    ctx.style_mut_of(egui::Theme::Dark, |style| {
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(46, 98, 158);
        style.visuals.selection.stroke =
            egui::Stroke::new(1.0, egui::Color32::from_rgb(100, 165, 235));
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(7.0, 3.5);
    });
    ctx.style_mut_of(egui::Theme::Light, |style| {
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(56, 118, 194);
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(7.0, 3.5);
    });
}

impl eframe::App for KrateApp {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.settings);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut ipc_incoming: Vec<(Vec<PathBuf>, bool)> = Vec::new();
        if let Some(ref rx) = self.ipc_rx {
            while let Ok(msg) = rx.try_recv() {
                ipc_incoming.push(msg);
            }
        }
        if !ipc_incoming.is_empty() {
            for (paths, append) in ipc_incoming {
                if !paths.is_empty() {
                    self.scan_paths(paths, append);
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.handle_close_guard(&ctx);
        self.process_worker_events(&ctx);
        self.handle_shortcuts_and_dnd(&ctx);

        if self.view_dirty {
            self.refresh_visible_view();
        }
        self.ensure_selected_covers_loaded();

        toolbar::show_toolbar(self, ui);
        status::show_status_bar(self, ui);
        editor::show_editor_panel(self, ui);
        table::show_table_panel(self, ui);
        dialogs::show_dialogs(self, &ctx);

        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering {
            let s = self.strings();
            let screen_rect = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("dnd_overlay"),
            ));
            painter.rect_filled(
                screen_rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(24, 82, 148, 120),
            );
            painter.text(
                screen_rect.center(),
                egui::Align2::CENTER_CENTER,
                s.dnd_overlay,
                egui::FontId::proportional(18.0),
                egui::Color32::WHITE,
            );
        }
    }
}
