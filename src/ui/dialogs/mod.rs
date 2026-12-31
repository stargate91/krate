mod batch;
mod columns;
mod confirm;
mod covers;
mod export;
mod extended;
mod filter_history;
mod find;
mod help;
mod numbering;
mod online_search;
mod options;
mod patterns;
mod scan_errors;
mod widgets;

pub use batch::BatchDialogState;
pub use columns::ColumnsDialogState;
pub use covers::ManageCoversDialogState;
pub use export::ExportDialogState;
pub use extended::ExtendedTagsDialogState;
pub use filter_history::FilterHistoryDialogState;
pub use find::FindDialogState;
pub use numbering::NumberingDialogState;
pub use online_search::{OnlineSearchDialogState, OnlineSearchStep};
pub use options::OptionsDialogState;
pub use patterns::PatternDialogsState;
pub use widgets::{
    PatternHelperKind, PreviewCache, common_extended_field_suggestions, compact_dialog_window,
    dialog_bottom_panel, dialog_footer, dialog_scroll_box, dialog_shell, dialog_window,
    format_pattern_field_with_kind, format_string_field, insert_snippet_into_text_edit,
    render_mp3tag_field_combo, show_krate_modal,
};

use eframe::egui;

use crate::ui::KrateApp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveDialog {
    #[default]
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
    FilterHistory,
    Find,
    Export,
    MusicBrainz,
    Columns,
    Options,
    ScanErrors,
    ManageCovers,
    ConfirmClose,
    ConfirmDelete,
    ConfirmStripTags,
    PromptSaveTagPanel,
    InfoNotice,
    HelpShortcuts,
}

#[derive(Default)]
pub struct DialogState {
    pub active: ActiveDialog,
    pub patterns: PatternDialogsState,
    pub numbering: NumberingDialogState,
    pub batch: BatchDialogState,
    pub extended: ExtendedTagsDialogState,
    pub filter_history: FilterHistoryDialogState,
    pub find: FindDialogState,
    pub export: ExportDialogState,
    pub online: OnlineSearchDialogState,
    pub options: OptionsDialogState,
    pub columns: ColumnsDialogState,
    pub covers: ManageCoversDialogState,
    pub cover_zoom_open: bool,
    pub cover_desc_dialog: Option<(usize, String)>,
    pub info_notice: Option<(String, String)>,
}

pub fn show_dialogs(app: &mut KrateApp, ctx: &egui::Context) {
    match app.dialogs.active {
        ActiveDialog::None => {}
        ActiveDialog::TagToFilename => patterns::show_tag_to_filename(app, ctx),
        ActiveDialog::FilenameToTag => patterns::show_filename_to_tag(app, ctx),
        ActiveDialog::FilenameToFilename => patterns::show_filename_to_filename(app, ctx),
        ActiveDialog::TextToTag => patterns::show_text_to_tag(app, ctx),
        ActiveDialog::TagToTag => patterns::show_tag_to_tag(app, ctx),
        ActiveDialog::TrackNumbering => numbering::show_track_numbering(app, ctx),
        ActiveDialog::QuickAction => batch::show_quick_action(app, ctx),
        ActiveDialog::BatchActions => batch::show_batch_actions(app, ctx),
        ActiveDialog::ExtendedTags => extended::show_extended_tags(app, ctx),
        ActiveDialog::FilterHistory => filter_history::show_filter_history_dialog(app, ctx),
        ActiveDialog::Find => find::show_find_dialog(app, ctx),
        ActiveDialog::Export => export::show_export_dialog(app, ctx),
        ActiveDialog::MusicBrainz => online_search::show_online_search_dialog(app, ctx),
        ActiveDialog::Columns => columns::show_columns_dialog(app, ctx),
        ActiveDialog::Options => options::show_options_dialog(app, ctx),
        ActiveDialog::ScanErrors => scan_errors::show_scan_errors_dialog(app, ctx),
        ActiveDialog::ManageCovers => covers::show_manage_covers_dialog(app, ctx),
        ActiveDialog::ConfirmClose => confirm::show_confirm_close_dialog(app, ctx),
        ActiveDialog::ConfirmDelete => confirm::show_confirm_delete_dialog(app, ctx),
        ActiveDialog::ConfirmStripTags => confirm::show_confirm_strip_dialog(app, ctx),
        ActiveDialog::PromptSaveTagPanel => confirm::show_prompt_save_tag_panel_dialog(app, ctx),
        ActiveDialog::InfoNotice => confirm::show_info_notice_dialog(app, ctx),
        ActiveDialog::HelpShortcuts => help::show_help_dialog(app, ctx),
    }
}
