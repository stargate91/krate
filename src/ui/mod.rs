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
use std::time::{Duration, Instant};

use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::{CoverArt, TagData};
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

#[derive(Debug, Clone)]
pub enum PendingSelectionAction {
    SelectRow {
        vis_idx: usize,
        track_id: u64,
        ctrl: bool,
        shift: bool,
    },
    StepArrow {
        delta: isize,
        shift: bool,
    },
    DoubleClick {
        track_id: u64,
    },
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
    pub io_active: bool,
    pub io_started_at: Option<Instant>,
    pub io_title: String,
    pub io_done: usize,
    pub io_total: usize,
    pub io_errors: usize,
    pub io_current_file: String,
    pub io_cancel_requested: bool,
    pub io_cancellable: bool,
}

impl WorkerStatus {
    pub fn begin_io(&mut self, title: impl Into<String>, total: usize, cancellable: bool) {
        self.io_active = true;
        self.io_started_at = Some(Instant::now());
        self.io_title = title.into();
        self.io_done = 0;
        self.io_total = total;
        self.io_errors = 0;
        self.io_current_file.clear();
        self.io_cancel_requested = false;
        self.io_cancellable = cancellable;
    }

    pub fn finish_io(&mut self) {
        self.io_active = false;
        self.io_started_at = None;
        self.io_current_file.clear();
        self.io_cancel_requested = false;
    }

    pub fn is_blocking_io_active(&self) -> bool {
        self.io_active
    }

    pub fn show_blocking_io_modal(&self) -> bool {
        self.io_active
            && (self.io_total > 5
                || self
                    .io_started_at
                    .is_some_and(|t| t.elapsed() >= Duration::from_millis(150)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FocusZone {
    #[default]
    Table,
    TagPanel,
    FilterBar,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct StatusTotalsCache {
    pub vis_count: usize,
    pub total_count: usize,
    pub vis_secs: u64,
    pub vis_bytes: u64,
    pub sel_count: usize,
    pub sel_secs: u64,
    pub sel_bytes: u64,
}

pub struct KrateApp {
    pub settings: AppSettings,
    pub ws: WorkspaceState,
    pub table: TableInteractionState,
    pub editor: EditorPanelState,
    pub covers: CoverUiState,
    pub persistence: AppPersistenceState,

    pub active_focus_zone: FocusZone,
    pub filter_focus_requested: bool,
    pub filter_dirty_for_history: bool,
    pub tag_clipboard: Vec<(TagData, Option<Vec<CoverArt>>)>,

    pub app_logo_texture: Option<egui::TextureHandle>,
    pub frame_dirty_count: usize,
    pub cached_dirty_count: (u64, usize),
    pub status_totals_cache: ((u64, usize, usize), StatusTotalsCache),
    pub ui_rev: u64,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,

    pub last_scan_paths: Vec<PathBuf>,
    pub pending_delete_ids: Vec<u64>,
    pub pending_strip_ids: Vec<u64>,
    pub pending_selection_action: Option<PendingSelectionAction>,
    pub pending_after_save_action: Option<PendingSelectionAction>,
    pub pending_cover_save_label: Option<(String, Vec<(u64, TagData, Option<Vec<CoverArt>>)>)>,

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
        let mut table = TableInteractionState::default();
        let boot = persistence::bootstrap_app_state(
            cc.storage,
            &mut dialogs,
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

        let (undo_label, redo_label) = boot
            .db
            .as_ref()
            .and_then(|db| db.undo_redo_labels().ok())
            .unwrap_or((None, None));

        Self {
            settings: boot.settings,
            ws,
            table,
            editor: EditorPanelState::default(),
            covers: CoverUiState::default(),
            persistence: AppPersistenceState::new(boot.db),
            active_focus_zone: FocusZone::Table,
            filter_focus_requested: false,
            filter_dirty_for_history: false,
            tag_clipboard: Vec::new(),
            app_logo_texture: crate::ui::icons::load_app_logo_texture(&cc.egui_ctx),
            frame_dirty_count: 0,
            cached_dirty_count: (0, 0),
            status_totals_cache: ((0, 0, 0), StatusTotalsCache::default()),
            ui_rev: 1,
            undo_label,
            redo_label,
            last_scan_paths: Vec::new(),
            pending_delete_ids: Vec::new(),
            pending_strip_ids: Vec::new(),
            pending_selection_action: None,
            pending_after_save_action: None,
            pending_cover_save_label: None,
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
        self.process_worker_events(&ctx);
        let io_blocking = self.worker_status.is_blocking_io_active();
        if !io_blocking {
            self.handle_close_guard(&ctx);
            self.handle_shortcuts(&ctx);
            self.handle_dropped_files(&ctx);
        } else if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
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
        if self.worker_status.show_blocking_io_modal() {
            show_blocking_io_progress_modal(self, &ctx, &tokens);
        } else if self.worker_status.is_blocking_io_active() {
            ctx.request_repaint_after(Duration::from_millis(40));
        } else if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            dnd::render_dnd_overlay(&ctx, self.strings().dnd_overlay, &tokens);
        }

        rack_ui::handle_window_resize_edges(&ctx, tokens.border_subtle);
    }
}

fn show_blocking_io_progress_modal(
    app: &mut KrateApp,
    ctx: &egui::Context,
    tokens: &rack_ui::ThemeTokens,
) {
    let s = app.strings();
    let total = app.worker_status.io_total.max(1);
    let done = app.worker_status.io_done.min(total);
    let frac = (done as f32 / total as f32).clamp(0.0, 1.0);

    egui::Modal::new(egui::Id::unique("blocking_io_progress_modal"))
        .backdrop_color(egui::Color32::from_black_alpha(140))
        .show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.set_max_width(440.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.strong(&app.worker_status.io_title);

                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(f32::INFINITY)
                        .text(format!("{done} / {total}  ({:.0}%)", frac * 100.0)),
                );

                if !app.worker_status.io_current_file.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&app.worker_status.io_current_file)
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        )
                        .truncate(),
                    );
                }

                if app.worker_status.io_errors > 0 {
                    ui.label(
                        egui::RichText::new(format!(
                            "Errors: {}",
                            app.worker_status.io_errors
                        ))
                        .small()
                        .color(tokens.danger),
                    );
                }

                if app.worker_status.io_cancellable {
                    ui.add_space(2.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_label = if app.worker_status.io_cancel_requested {
                            "Cancelling..."
                        } else {
                            s.btn_cancel
                        };
                        if ui
                            .add_enabled(
                                !app.worker_status.io_cancel_requested,
                                egui::Button::new(btn_label),
                            )
                            .clicked()
                        {
                            app.worker_status.io_cancel_requested = true;
                            app.worker.cancel_current_io();
                        }
                    });
                }
            });
        });
}

impl KrateApp {
    fn handle_close_guard(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested
            && !self.allow_close
            && self.ws.dirty_count() > 0
            && self.settings.messages.confirm_unsaved_changes
        {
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