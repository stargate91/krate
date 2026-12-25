pub mod commands;
pub mod cover_preview;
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

use crate::core::export::load_export_templates;
use crate::core::i18n::Strings;
use crate::core::model::{CoverArt, TagData, Track, TrackSnapshot, UndoHistory};
use crate::core::numbering::NumberingOptions;
use crate::core::player::AudioPreviewPlayer;
use crate::core::settings::{AppSettings, ThemeMode};
use crate::core::sort::SortColumnSpec;
use crate::core::src_script::{SrcScriptDef, load_src_scripts};
use crate::core::websources::{WebSourceDef, default_websources_dir, load_web_sources};
use crate::worker::WorkerHandle;

pub use dialogs::{
    BatchDialogState, ColumnsDialogState, ExportDialogState, ExtendedTagsDialogState,
    ManageCoversDialogState, OnlineSearchDialogState, OptionsDialogState,
};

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
    pub batch: BatchDialogState,
    pub extended: ExtendedTagsDialogState,
    pub export: ExportDialogState,
    pub online: OnlineSearchDialogState,
    pub options: OptionsDialogState,
    pub columns: ColumnsDialogState,
    pub covers: ManageCoversDialogState,
    pub text_to_tag_content: String,
    pub cover_zoom_open: bool,
    pub export_templates: Vec<(String, String)>,
    pub web_sources: Vec<WebSourceDef>,
    pub src_scripts: Vec<SrcScriptDef>,
}

impl Default for DialogState {
    fn default() -> Self {
        Self {
            active: ActiveDialog::None,
            numbering: NumberingOptions::default(),
            batch: BatchDialogState::default(),
            extended: ExtendedTagsDialogState::default(),
            export: ExportDialogState::default(),
            online: OnlineSearchDialogState::default(),
            options: OptionsDialogState::default(),
            columns: ColumnsDialogState::default(),
            covers: ManageCoversDialogState::default(),
            text_to_tag_content: String::new(),
            cover_zoom_open: false,
            export_templates: load_export_templates(None),
            web_sources: load_web_sources(None),
            src_scripts: load_src_scripts(&default_websources_dir()),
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