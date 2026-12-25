pub mod commands;
pub mod cover_preview;
pub mod definitions;
pub mod dialogs;
pub mod editor;
pub mod events;
pub mod icons;
pub mod shortcuts;
pub mod status;
pub mod table;
pub mod toolbar;
pub mod view_state;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

use crate::core::actions::{ActionGroup, BatchAction, BatchPreviewChange};
use crate::core::cover_cache::CoverCache;
use crate::core::export::{ExportFormat, ExportOutput, PlaylistFormat};
use crate::core::i18n::Strings;
use crate::core::model::{CoverArt, MultiCoverSummary, TagData, TrackSnapshot};
use crate::core::numbering::{NumberingOptions, NumberingPreviewRow};
use crate::core::pattern::{
    ParsedAnyTagPreview, RenamePreview, TagToTagPreviewRow, TextTagPreview,
};
use crate::core::player::AudioPreviewPlayer;
use crate::core::settings::{AppSettings, ThemeMode};
use crate::core::workspace::WorkspaceState;
use crate::worker::WorkerHandle;
use definitions::ExternalDefinitions;
use dialogs::PreviewCache;

pub use crate::core::platform::split_command_args;

pub use dialogs::{
    BatchDialogState, ColumnsDialogState, ExportDialogState, ExtendedTagsDialogState,
    ManageCoversDialogState, OnlineSearchDialogState, OptionsDialogState,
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

#[derive(Debug, Clone)]
pub struct InlineCellEdit {
    pub track_id: u64,
    pub field_name: String,
    pub buffer: String,
    pub just_started: bool,
}

type CharReplaceRules = Vec<(String, String)>;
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
    pub export: ExportDialogState,
    pub online: OnlineSearchDialogState,
    pub options: OptionsDialogState,
    pub columns: ColumnsDialogState,
    pub covers: ManageCoversDialogState,
    pub text_to_tag_content: String,
    pub cover_zoom_open: bool,
    pub t2f_preview: PreviewCache<(u64, String, bool, CharReplaceRules), Vec<RenamePreview>>,
    pub f2f_preview:
        PreviewCache<(u64, String, String, CharReplaceRules), Result<Vec<RenamePreview>, String>>,
    pub f2t_preview: PreviewCache<(u64, String), Result<Vec<ParsedAnyTagPreview>, String>>,
    pub text2tag_preview: PreviewCache<(u64, String, String), Result<Vec<TextTagPreview>, String>>,
    pub t2t_preview:
        PreviewCache<(u64, String, String, CharReplaceRules), Vec<TagToTagPreviewRow>>,
    pub numbering_preview: PreviewCache<(u64, NumberingOptions), Vec<NumberingPreviewRow>>,
    pub playlist_preview: PreviewCache<(u64, PlaylistFormat, bool, bool, String), (String, String)>,
    pub metadata_preview: PreviewCache<MetadataExportPreviewKey, (ExportOutput, String)>,
    pub batch_single_preview: PreviewCache<(u64, BatchAction), BatchSinglePreviewVal>,
    pub batch_group_preview: PreviewCache<(u64, ActionGroup), Result<Vec<BatchPreviewChange>, String>>,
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
    pub ws: WorkspaceState,
    pub last_clicked_edit_field: String,

    pub filter_focus_requested: bool,
    pub inline_edit: Option<InlineCellEdit>,
    pub tag_clipboard: Vec<(TagData, Option<Vec<CoverArt>>)>,

    pub editor_buffers: HashMap<String, String>,
    pub editor_keep: HashMap<String, bool>,
    pub editor_dirty_fields: HashSet<String>,
    pub editor_extra_dirty: bool,
    pub editor_sync_needed: bool,

    pub cover_cache: CoverCache,
    pub cached_cover_summary: Option<MultiCoverSummary>,
    pub pending_cover_history: Option<(String, Vec<TrackSnapshot>)>,
    pub cover_texture: Option<(u64, usize, egui::TextureHandle)>,
    pub cover_zoom_texture: Option<(u64, usize, egui::TextureHandle)>,
    pub app_logo_texture: Option<egui::TextureHandle>,
    pub selected_cover_idx: usize,
    pub cover_drop_rect: Option<egui::Rect>,

    pub frame_dirty_count: usize,
    pub ui_rev: u64,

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
    pub definitions: ExternalDefinitions,
    pub ipc_rx: Option<std::sync::mpsc::Receiver<(Vec<PathBuf>, bool)>>,
}

impl KrateApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut settings: AppSettings = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        settings.normalize();
        settings.load_user_mta_actions();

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
            ws: WorkspaceState::default(),
            last_clicked_edit_field: "TITLE".to_string(),
            filter_focus_requested: false,
            inline_edit: None,
            tag_clipboard: Vec::new(),
            editor_buffers: HashMap::new(),
            editor_keep: HashMap::new(),
            editor_dirty_fields: HashSet::new(),
            editor_extra_dirty: false,
            editor_sync_needed: true,
            cover_cache: CoverCache::default(),
            cached_cover_summary: None,
            pending_cover_history: None,
            cover_texture: None,
            cover_zoom_texture: None,
            app_logo_texture: crate::ui::icons::load_app_logo_texture(&cc.egui_ctx),
            selected_cover_idx: 0,
            cover_drop_rect: None,
            frame_dirty_count: 0,
            ui_rev: 1,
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
            definitions: ExternalDefinitions::load_from_disk(),
            ipc_rx: None,
        }
    }

    pub fn strings(&self) -> &'static Strings {
        self.settings.locale.strings()
    }

    pub fn invalidate_selection_caches(&mut self) {
        self.cover_texture = None;
        self.cover_zoom_texture = None;
        self.cached_cover_summary = None;
        self.editor_sync_needed = true;
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }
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

        if self.ws.view_dirty || self.editor_sync_needed {
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if self.ws.view_dirty {
            self.ws
                .refresh_visible_view(&self.settings, self.worker_status.scanning);
        }
        self.ensure_selected_covers_loaded();
        self.frame_dirty_count = self.ws.dirty_count();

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