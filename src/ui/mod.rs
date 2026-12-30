pub mod combo_input;
pub mod commands;
pub mod cover_preview;
pub mod definitions;
pub mod dialogs;
mod dnd;
pub mod editor;
pub mod events;
pub mod icons;
mod menus_shared;
mod persistence;
pub mod scrollbar;
pub mod shortcuts;
pub mod status;
pub mod table;
pub mod toolbar;
pub mod view_state;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::{CoverArt, TagData};
use crate::core::player::AudioPreviewPlayer;
use crate::core::settings::{AppSettings, ThemeMode};
use crate::core::workspace::WorkspaceState;
use crate::worker::WorkerHandle;
use cover_preview::CoverUiState;
use definitions::ExternalDefinitions;
use editor::EditorPanelState;
use persistence::AppPersistenceState;
use table::{InlineCellEdit, TableInteractionState};

pub use crate::core::platform::split_command_args;

pub use dialogs::{
    ActiveDialog, BatchDialogState, ColumnsDialogState, DialogState, ExportDialogState,
    ExtendedTagsDialogState, FilterHistoryDialogState, ManageCoversDialogState,
    OnlineSearchDialogState, OptionsDialogState,
};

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
    pub table: TableInteractionState,
    pub editor: EditorPanelState,
    pub covers: CoverUiState,
    pub persistence: AppPersistenceState,

    pub filter_focus_requested: bool,
    pub filter_dirty_for_history: bool,
    pub tag_clipboard: Vec<(TagData, Option<Vec<CoverArt>>)>,

    pub app_logo_texture: Option<egui::TextureHandle>,
    pub frame_dirty_count: usize,
    pub cached_dirty_count: (u64, usize),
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
}

impl KrateApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut dialogs = DialogState::default();
        let mut player = AudioPreviewPlayer::default();
        let mut table = TableInteractionState::default();
        let boot = persistence::bootstrap_app_state(
            cc.storage,
            &mut dialogs,
            &mut player,
            &mut table.last_clicked_edit_field,
        );

        rack_ui::install_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, boot.settings.ui.theme);

        let ctx_clone = cc.egui_ctx.clone();
        let worker = WorkerHandle::spawn(Arc::new(move || {
            ctx_clone.request_repaint();
        }));

        let initial_msg = if boot.settings_corrupt {
            "Stored settings were incompatible/corrupt and reset to defaults (see logs)."
                .to_string()
        } else {
            boot.settings.ui.locale.strings().ready_hint.to_string()
        };
        let mut ws = WorkspaceState::default();
        if let Some(sort_stack) = boot.initial_sort_stack {
            ws.sort_stack = sort_stack;
        }

        Self {
            settings: boot.settings,
            ws,
            table,
            editor: EditorPanelState::default(),
            covers: CoverUiState::default(),
            persistence: AppPersistenceState::new(boot.db),
            filter_focus_requested: false,
            filter_dirty_for_history: false,
            tag_clipboard: Vec::new(),
            app_logo_texture: crate::ui::icons::load_app_logo_texture(&cc.egui_ctx),
            frame_dirty_count: 0,
            cached_dirty_count: (0, 0),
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
        }
    }

    pub fn strings(&self) -> &'static Strings {
        self.settings.ui.locale.strings()
    }

    pub fn invalidate_selection_caches(&mut self) {
        self.covers.invalidate_selection();
        self.editor.sync_needed = true;
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }

    pub fn mark_tracks_mutated(&mut self, refresh_sort: bool) {
        self.covers.invalidate_selection();
        self.editor.sync_needed = true;
        self.ws.view_dirty = true;
        if refresh_sort {
            self.ws.sort_needed = true;
        }
        self.ws.bump_drafts_rev();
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
        match self.settings.export_settings_json() {
            Ok(json) => storage.set_string(eframe::APP_KEY, json),
            Err(e) => tracing::warn!(error = %e, "Failed serializing AppSettings for eframe storage"),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_ipc_requests(&ctx);
        self.handle_close_guard(&ctx);
        self.process_worker_events(&ctx);
        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);
        self.maybe_persist_debounced();

        if let Some(needs_sort) = self.editor.take_due_view_refresh(false) {
            self.ws.flush_pending_coalesce();
            self.ws.view_dirty = true;
            if needs_sort {
                self.ws.sort_needed = true;
            }
        }
        if let Some(deadline) = self.table.pending_filter_refresh
            && std::time::Instant::now() >= deadline
        {
            self.table.pending_filter_refresh = None;
            self.ws.view_dirty = true;
        }
        if self.ws.view_dirty || self.editor.sync_needed {
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if self.ws.view_dirty {
            self.ws
                .refresh_visible_view(&self.settings, self.worker_status.scanning);
        }
        self.ensure_selected_covers_loaded();
        if self.cached_dirty_count.0 != self.ws.content_rev {
            self.cached_dirty_count = (self.ws.content_rev, self.ws.dirty_count());
        }
        self.frame_dirty_count = self.cached_dirty_count.1;

        toolbar::show_toolbar(self, ui);
        status::show_status_bar(self, ui);
        table::show_filter_bar(self, ui);
        editor::show_editor_panel(self, ui);
        table::show_table_panel(self, ui);
        dialogs::show_dialogs(self, &ctx);

        let tokens = rack_ui::theme_tokens(&ctx);
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            dnd::render_dnd_overlay(&ctx, self.strings().dnd_overlay, &tokens);
        }

        rack_ui::handle_window_resize_edges(&ctx, tokens.border_subtle);
    }
}

impl KrateApp {
    fn handle_close_guard(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && !self.allow_close && self.ws.dirty_count() > 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialogs.active = ActiveDialog::ConfirmClose;
        }
    }

    fn poll_ipc_requests(&mut self, ctx: &egui::Context) {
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
    }
}