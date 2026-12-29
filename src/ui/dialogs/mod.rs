mod batch;
mod columns;
mod confirm;
mod covers;
mod export;
mod extended;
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
pub use online_search::{OnlineSearchDialogState, OnlineSearchStep};
pub use options::OptionsDialogState;
pub use widgets::{common_extended_field_suggestions, dialog_footer, format_string_field};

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

use crate::ui::{ActiveDialog, KrateApp};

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
