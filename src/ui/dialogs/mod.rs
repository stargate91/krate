mod batch;
mod columns;
mod confirm;
mod covers;
mod export;
mod extended;
mod filter_history;
mod help;
mod numbering;
mod online_search;
mod options;
mod patterns;
mod scan_errors;
mod widgets;

pub use batch::{BatchDialogState, BatchTab};
pub use columns::ColumnsDialogState;
pub use covers::ManageCoversDialogState;
pub use export::ExportDialogState;
pub use extended::ExtendedTagsDialogState;
pub use filter_history::FilterHistoryDialogState;
pub use online_search::{OnlineSearchDialogState, OnlineSearchStep};
pub use options::OptionsDialogState;
pub use widgets::{
    common_extended_field_suggestions, dialog_footer, format_string_field,
    insert_snippet_into_text_edit,
};

use crate::core::actions::{ActionGroup, BatchAction, BatchPreviewChange};
use crate::core::export::{ExportFormat, ExportOutput, PlaylistFormat};
use crate::core::numbering::{NumberingOptions, NumberingPreviewRow};
use crate::core::pattern::{
    ParsedAnyTagPreview, RenamePreview, TagToTagPreviewRow, TextTagPreview,
};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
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
    Export,
    MusicBrainz,
    Columns,
    Options,
    ScanErrors,
    ManageCovers,
    ConfirmClose,
    ConfirmDelete,
    ConfirmStripTags,
    HelpShortcuts,
}

type CharReplaceRules = Vec<(String, String)>;
type RenamePreviewResult = Result<Vec<RenamePreview>, String>;
type MetadataExportPreviewKey = (
    u64,
    ExportFormat,
    String,
    String,
    String,
    Option<String>,
    Vec<(String, String)>,
);
type BatchSinglePreviewVal = (bool, Result<Vec<BatchPreviewChange>, String>);

#[derive(Default)]
pub struct DialogState {
    pub active: ActiveDialog,
    pub numbering: NumberingOptions,
    pub batch: BatchDialogState,
    pub extended: ExtendedTagsDialogState,
    pub filter_history: FilterHistoryDialogState,
    pub export: ExportDialogState,
    pub online: OnlineSearchDialogState,
    pub options: OptionsDialogState,
    pub columns: ColumnsDialogState,
    pub covers: ManageCoversDialogState,
    pub text_to_tag_content: String,
    pub cover_zoom_open: bool,
    pub cover_desc_dialog: Option<(usize, String)>,
    pub t2f_preview: PreviewCache<(u64, String, bool, CharReplaceRules), Vec<RenamePreview>>,
    pub f2f_preview: PreviewCache<(u64, String, String, CharReplaceRules), RenamePreviewResult>,
    pub f2t_preview: PreviewCache<(u64, String), Result<Vec<ParsedAnyTagPreview>, String>>,
    pub text2tag_preview: PreviewCache<(u64, String, String), Result<Vec<TextTagPreview>, String>>,
    pub t2t_preview:
        PreviewCache<(u64, String, String, CharReplaceRules), Vec<TagToTagPreviewRow>>,
    pub numbering_preview: PreviewCache<(u64, NumberingOptions), Vec<NumberingPreviewRow>>,
    pub playlist_preview: PreviewCache<(u64, PlaylistFormat, bool, String), (String, String)>,
    pub metadata_preview: PreviewCache<MetadataExportPreviewKey, (ExportOutput, String)>,
    pub batch_single_preview: PreviewCache<(u64, BatchAction), BatchSinglePreviewVal>,
    pub batch_group_preview: PreviewCache<(u64, ActionGroup), Result<Vec<BatchPreviewChange>, String>>,
}

pub struct PreviewCache<K, V> {
    key: Option<K>,
    value: Option<V>,
}

impl<K, V> Default for PreviewCache<K, V> {
    fn default() -> Self {
        Self {
            key: None,
            value: None,
        }
    }
}

impl<K: PartialEq, V> PreviewCache<K, V> {
    pub fn get_or_compute(&mut self, key: K, compute: impl FnOnce() -> V) -> &V {
        if self.key.as_ref() != Some(&key) || self.value.is_none() {
            self.value = Some(compute());
            self.key = Some(key);
        }
        self.value.as_ref().expect("preview cache populated")
    }
}

use eframe::egui;

use crate::ui::KrateApp;

/// Creates a centered, viewport-clamped `egui::Window` with consistent sizing constraints.
pub fn dialog_window<'a>(
    ctx: &egui::Context,
    id_salt: &str,
    title: impl Into<egui::WidgetText>,
    open: &'a mut bool,
    default_size: [f32; 2],
    min_size: [f32; 2],
) -> egui::Window<'a> {
    let screen = ctx.content_rect();
    let max_size = screen.size() * 0.94;
    let clamped_default = egui::vec2(
        default_size[0].min(max_size.x.max(min_size[0])),
        default_size[1].min(max_size.y.max(min_size[1])),
    );
    let default_pos = screen.center() - clamped_default * 0.5;
    egui::Window::new(title)
        .id(egui::Id::unique(id_salt))
        .open(open)
        .default_pos(default_pos)
        .default_size(clamped_default)
        .min_size(min_size)
        .max_size(max_size)
        .resizable(true)
}

/// Docks a bottom footer panel inside a dialog window before rendering its expanding body,
/// subtracting the exact footer height from `ui.available_height()` so panels never grow frame-by-frame.
pub fn dialog_bottom_panel(
    ui: &mut egui::Ui,
    id_salt: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Panel::bottom(id_salt)
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.separator();
            add_contents(ui);
        });
}

/// Renders a viewport-clamped, resizable modal dialog window with a docked bottom footer.
///
/// Docking the footer via `Panel::bottom` BEFORE evaluating `body` ensures `ui.available_height()`
/// inside `body` equals the exact remaining space, preventing vertical growth feedback loops.
#[allow(clippy::too_many_arguments)]
pub fn dialog_shell<S>(
    ctx: &egui::Context,
    state: &mut S,
    id_salt: &str,
    title: impl Into<egui::WidgetText>,
    open: &mut bool,
    default_size: [f32; 2],
    min_size: [f32; 2],
    footer: impl FnOnce(&mut S, &mut egui::Ui),
    body: impl FnOnce(&mut S, &mut egui::Ui),
) {
    let footer_id = format!("{id_salt}_footer");
    dialog_window(ctx, id_salt, title, open, default_size, min_size).show(ctx, |ui| {
        dialog_bottom_panel(ui, &footer_id, |ui| footer(state, ui));
        body(state, ui);
    });
}

/// Fills the remaining dialog space with a bordered `Frame::group` and vertical scroll area.
pub fn dialog_scroll_box(
    ui: &mut egui::Ui,
    id_salt: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let w = ui.available_width();
    let h = (ui.available_height() - 2.0).max(100.0);
    ui.allocate_ui_with_layout(
        egui::vec2(w, h),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let iw = ui.available_width();
                let ih = ui.available_height().max(80.0);
                ui.set_min_size(egui::vec2(iw, ih));
                crate::ui::scrollbar::krate_scroll_vertical_fill(ui, id_salt, ih, add_contents);
            });
        },
    );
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
        ActiveDialog::Export => export::show_export_dialog(app, ctx),
        ActiveDialog::MusicBrainz => online_search::show_online_search_dialog(app, ctx),
        ActiveDialog::Columns => columns::show_columns_dialog(app, ctx),
        ActiveDialog::Options => options::show_options_dialog(app, ctx),
        ActiveDialog::ScanErrors => scan_errors::show_scan_errors_dialog(app, ctx),
        ActiveDialog::ManageCovers => covers::show_manage_covers_dialog(app, ctx),
        ActiveDialog::ConfirmClose => confirm::show_confirm_close_dialog(app, ctx),
        ActiveDialog::ConfirmDelete => confirm::show_confirm_delete_dialog(app, ctx),
        ActiveDialog::ConfirmStripTags => confirm::show_confirm_strip_dialog(app, ctx),
        ActiveDialog::HelpShortcuts => help::show_help_dialog(app, ctx),
    }
}
