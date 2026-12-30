pub mod combo_input;
pub mod commands;
pub mod cover_preview;
pub mod definitions;
pub mod dialogs;
pub mod editor;
pub mod events;
pub mod icons;
mod persistence;
pub mod scrollbar;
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
use crate::core::library_db::{LibraryDb, TagDraftRecord};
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
    FilterHistoryDialogState, ManageCoversDialogState, OnlineSearchDialogState, OptionsDialogState,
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

#[derive(Debug, Clone)]
pub struct InlineCellEdit {
    pub track_id: u64,
    pub field_name: String,
    pub buffer: String,
    pub just_started: bool,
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
    pub filter_dirty_for_history: bool,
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
    pub cover_thumb_cache: cover_preview::CoverThumbCache,
    pub cover_zoom_texture: Option<(u64, usize, egui::TextureHandle)>,
    pub app_logo_texture: Option<egui::TextureHandle>,
    pub selected_cover_idx: usize,
    pub cover_drop_rect: Option<egui::Rect>,

    pub frame_dirty_count: usize,
    pub cached_dirty_count: (u64, usize),
    pub row_pressed_on_down: bool,
    pub last_clicked_cell: Option<(u64, usize)>,
    pub armed_inline_edit_cell: Option<(u64, usize, String)>,
    pub dragging_col_id: Option<String>,
    pub ui_rev: u64,

    pub last_scan_paths: Vec<PathBuf>,
    pub pending_delete_ids: Vec<u64>,
    pub pending_strip_ids: Vec<u64>,

    pub player: AudioPreviewPlayer,
    pub player_scrub_secs: Option<f32>,
    pub scan_error_log: Vec<(PathBuf, String)>,

    pub allow_close: bool,
    pub pending_close_after_save: bool,

    pub worker: WorkerHandle,
    pub worker_status: WorkerStatus,
    pub status_message: String,
    pub dialogs: DialogState,
    pub definitions: ExternalDefinitions,
    pub ipc_rx: Option<std::sync::mpsc::Receiver<(Vec<PathBuf>, bool)>>,

    pub state_db: Option<LibraryDb>,
    pub active_drafts_cache: HashMap<String, TagDraftRecord>,
    pub restored_drafts_count: usize,
    pub pending_restore_selected_paths: Vec<PathBuf>,
    pub discarded_drafts_on_close: bool,
    pub last_persisted_rev: u64,
    pub last_persist_at: std::time::Instant,
}

impl KrateApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut state_db = match LibraryDb::open(&crate::core::platform::default_library_db_path()) {
            Ok(db) => Some(db),
            Err(e) => {
                tracing::warn!(error = %e, "Failed opening state SQLite DB; running without DB state persistence");
                None
            }
        };

        let mut settings_corrupt = false;
        let mut settings = if let Some(ref db) = state_db {
            match db.load_app_settings() {
                Ok(Some(loaded)) => loaded,
                Ok(None) => {
                    // One-time import from legacy eframe RON storage if present.
                    let imported = match cc.storage {
                        Some(s) if s.get_string(eframe::APP_KEY).is_some() => {
                            match eframe::get_value::<AppSettings>(s, eframe::APP_KEY) {
                                Some(parsed) => parsed,
                                None => {
                                    tracing::error!("Failed to deserialize persisted AppSettings; falling back to defaults");
                                    settings_corrupt = true;
                                    AppSettings::default()
                                }
                            }
                        }
                        _ => AppSettings::default(),
                    };
                    imported
                }
                Err(e) => {
                    tracing::warn!(error = %e, "Failed loading AppSettings from SQLite; falling back to defaults");
                    AppSettings::default()
                }
            }
        } else {
            match cc.storage {
                Some(s) if s.get_string(eframe::APP_KEY).is_some() => {
                    match eframe::get_value::<AppSettings>(s, eframe::APP_KEY) {
                        Some(parsed) => parsed,
                        None => {
                            tracing::error!("Failed to deserialize persisted AppSettings; falling back to defaults");
                            settings_corrupt = true;
                            AppSettings::default()
                        }
                    }
                }
                _ => AppSettings::default(),
            }
        };
        settings.normalize();
        if let Some(ref mut db) = state_db
            && matches!(db.load_app_settings(), Ok(None))
            && let Err(e) = db.save_app_settings(&settings)
        {
            tracing::warn!(error = %e, "Failed seeding initial AppSettings into SQLite");
        }

        rack_ui::install_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, settings.theme);

        let ctx_clone = cc.egui_ctx.clone();
        let worker = WorkerHandle::spawn(Arc::new(move || {
            ctx_clone.request_repaint();
        }));

        let initial_msg = if settings_corrupt {
            "Stored settings were incompatible/corrupt and reset to defaults (see logs)."
                .to_string()
        } else {
            settings.locale.strings().ready_hint.to_string()
        };
        let mut dialogs = DialogState {
            numbering: settings.numbering_options.clone(),
            ..Default::default()
        };
        let mut player = AudioPreviewPlayer::default();
        let mut last_clicked_edit_field = "TITLE".to_string();
        let mut ws = WorkspaceState::default();
        if let Some(ref db) = state_db {
            persistence::apply_loaded_ui_prefs(
                db,
                &mut dialogs,
                &mut player,
                &mut last_clicked_edit_field,
            );
            if let Ok(Some(sess)) = db.load_workspace_session()
                && !sess.sort_stack.is_empty()
            {
                ws.sort_stack = sess.sort_stack;
            }
        }

        Self {
            settings,
            ws,
            last_clicked_edit_field,
            filter_focus_requested: false,
            filter_dirty_for_history: false,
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
            cover_thumb_cache: cover_preview::CoverThumbCache::default(),
            cover_zoom_texture: None,
            app_logo_texture: crate::ui::icons::load_app_logo_texture(&cc.egui_ctx),
            selected_cover_idx: 0,
            cover_drop_rect: None,
            frame_dirty_count: 0,
            cached_dirty_count: (0, 0),
            row_pressed_on_down: false,
            last_clicked_cell: None,
            armed_inline_edit_cell: None,
            dragging_col_id: None,
            ui_rev: 1,
            last_scan_paths: Vec::new(),
            pending_delete_ids: Vec::new(),
            pending_strip_ids: Vec::new(),
            player,
            player_scrub_secs: None,
            scan_error_log: Vec::new(),
            allow_close: false,
            pending_close_after_save: false,
            worker,
            worker_status: WorkerStatus::default(),
            status_message: initial_msg,
            dialogs,
            definitions: ExternalDefinitions::load_from_disk(),
            ipc_rx: None,
            state_db,
            active_drafts_cache: HashMap::new(),
            restored_drafts_count: 0,
            pending_restore_selected_paths: Vec::new(),
            discarded_drafts_on_close: false,
            last_persisted_rev: 1,
            last_persist_at: std::time::Instant::now(),
        }
    }

    pub fn strings(&self) -> &'static Strings {
        self.settings.locale.strings()
    }

    pub fn invalidate_selection_caches(&mut self) {
        self.cover_zoom_texture = None;
        self.cached_cover_summary = None;
        self.editor_sync_needed = true;
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }
}

pub const KRATE_ACCENT_RGB: [u8; 3] = [56, 118, 194];

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let pref = match mode {
        ThemeMode::Dark => egui::ThemePreference::Dark,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::System => egui::ThemePreference::System,
    };
    rack_ui::apply_theme_preference(
        ctx,
        &rack_ui::ThemeSpec::graphite(KRATE_ACCENT_RGB),
        &rack_ui::ThemeSpec::light(KRATE_ACCENT_RGB),
        pref,
    );
}

impl eframe::App for KrateApp {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.persist_all_state();
        eframe::set_value(storage, eframe::APP_KEY, &self.settings);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut ipc_incoming: Vec<(Vec<PathBuf>, bool)> = Vec::new();
        let mut ipc_disconnected = false;
        if let Some(ref rx) = self.ipc_rx {
            loop {
                match rx.try_recv() {
                    Ok(msg) => ipc_incoming.push(msg),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        tracing::warn!("Single-instance IPC receiver disconnected");
                        ipc_disconnected = true;
                        break;
                    }
                }
            }
        }
        if ipc_disconnected {
            self.ipc_rx = None;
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
        self.maybe_persist_debounced();

        if self.ws.view_dirty || self.editor_sync_needed {
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if self.ws.view_dirty {
            self.ws
                .refresh_visible_view(&self.settings, self.worker_status.scanning);
        }
        self.ensure_selected_covers_loaded();
        if self.cached_dirty_count.0 != self.ui_rev {
            self.cached_dirty_count = (self.ui_rev, self.ws.dirty_count());
        }
        self.frame_dirty_count = self.cached_dirty_count.1;

        toolbar::show_toolbar(self, ui);
        status::show_status_bar(self, ui);
        table::show_filter_bar(self, ui);
        editor::show_editor_panel(self, ui);
        table::show_table_panel(self, ui);
        dialogs::show_dialogs(self, &ctx);

        let tokens = rack_ui::theme_tokens(&ctx);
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
                egui::Color32::from_rgba_unmultiplied(
                    tokens.accent.r(),
                    tokens.accent.g(),
                    tokens.accent.b(),
                    105,
                ),
            );
            painter.text(
                screen_rect.center(),
                egui::Align2::CENTER_CENTER,
                s.dnd_overlay,
                rack_ui::semibold_font(18.0),
                egui::Color32::WHITE,
            );
        }

        rack_ui::handle_window_resize_edges(&ctx, tokens.border_subtle);
    }
}