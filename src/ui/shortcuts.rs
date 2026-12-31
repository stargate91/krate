use eframe::egui::{self, Key};

use crate::ui::{ActiveDialog, FocusZone, KrateApp};

#[derive(Debug, Clone, Copy)]
enum ShortcutScope {
    Always,
    NotTyping,
    ListFocused,
    NoDialogInlineFree,
}

#[derive(Debug, Clone, Copy)]
struct ModMask {
    cmd: bool,
    shift: bool,
    alt: bool,
}

impl ModMask {
    const NONE: Self = Self { cmd: false, shift: false, alt: false };
    const CMD: Self = Self { cmd: true, shift: false, alt: false };
    const CMD_SHIFT: Self = Self { cmd: true, shift: true, alt: false };
    const CMD_ALT: Self = Self { cmd: true, shift: false, alt: true };
    const ALT: Self = Self { cmd: false, shift: false, alt: true };
    const ALT_SHIFT: Self = Self { cmd: false, shift: true, alt: true };
}

#[derive(Debug, Clone, Copy)]
enum ShortcutAction {
    SaveAll,
    StripAllTags,
    ReadSelectedTags,
    OpenFolder,
    AddFolder,
    OpenOptions,
    OpenFavoriteDir,
    AddCoverDialog,
    OpenManageCovers,
    ToggleTagPanel,
    OpenFind,
    ToggleFilterBar,
    NextFocusPane,
    PrevFocusPane,
    OpenExport,
    OpenTagSources,
    OpenTrackNumbering,
    SavePlaylistQuick,
    BatchGeneratePlaylists,
    CopyTags,
    CutTags,
    PasteTags,
    CopyFilesTo,
    MoveFilesTo,
    SelectAll,
    InvertSelection,
    UnselectAll,
    Undo,
    Redo,
    OpenDialog(ActiveDialog),
    OpenActionGroups,
    OpenQuickAction,
    OpenExtendedTags,
    MoveRowsUp,
    MoveRowsDown,
    MoveRowsTop,
    MoveRowsBottom,
    RefreshWorkspace,
    DeleteFromDisk,
    RemoveFromList,
    StartInlineEdit,
    LaunchExternalTool(usize),
}

struct ShortcutBinding {
    scope: ShortcutScope,
    mods: ModMask,
    key: Key,
    action: ShortcutAction,
}

const SHORTCUTS: &[ShortcutBinding] = &[
    ShortcutBinding { scope: ShortcutScope::Always, mods: ModMask::CMD, key: Key::S, action: ShortcutAction::SaveAll },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::R, action: ShortcutAction::StripAllTags },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::T, action: ShortcutAction::ReadSelectedTags },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::D, action: ShortcutAction::OpenFolder },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::H, action: ShortcutAction::AddFolder },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::O, action: ShortcutAction::OpenOptions },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::M, action: ShortcutAction::OpenFavoriteDir },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD_ALT, key: Key::A, action: ShortcutAction::AddCoverDialog },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD_ALT, key: Key::M, action: ShortcutAction::OpenManageCovers },
    ShortcutBinding { scope: ShortcutScope::Always, mods: ModMask::CMD, key: Key::Q, action: ShortcutAction::ToggleTagPanel },
    ShortcutBinding { scope: ShortcutScope::Always, mods: ModMask::CMD, key: Key::F, action: ShortcutAction::OpenFind },
    ShortcutBinding { scope: ShortcutScope::NoDialogInlineFree, mods: ModMask::NONE, key: Key::F3, action: ShortcutAction::ToggleFilterBar },
    ShortcutBinding { scope: ShortcutScope::NoDialogInlineFree, mods: ModMask::CMD, key: Key::Tab, action: ShortcutAction::NextFocusPane },
    ShortcutBinding { scope: ShortcutScope::NoDialogInlineFree, mods: ModMask::CMD_SHIFT, key: Key::Tab, action: ShortcutAction::PrevFocusPane },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::E, action: ShortcutAction::OpenExport },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::I, action: ShortcutAction::OpenTagSources },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::K, action: ShortcutAction::OpenTrackNumbering },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::P, action: ShortcutAction::SavePlaylistQuick },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD_SHIFT, key: Key::P, action: ShortcutAction::BatchGeneratePlaylists },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::C, action: ShortcutAction::CopyTags },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::X, action: ShortcutAction::CutTags },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::V, action: ShortcutAction::PasteTags },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD_SHIFT, key: Key::C, action: ShortcutAction::CopyFilesTo },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD_SHIFT, key: Key::V, action: ShortcutAction::MoveFilesTo },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::A, action: ShortcutAction::SelectAll },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD_SHIFT, key: Key::A, action: ShortcutAction::InvertSelection },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::U, action: ShortcutAction::UnselectAll },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::Z, action: ShortcutAction::Undo },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::Y, action: ShortcutAction::Redo },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD_SHIFT, key: Key::Z, action: ShortcutAction::Redo },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::Num1, action: ShortcutAction::OpenDialog(ActiveDialog::TagToFilename) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::Num2, action: ShortcutAction::OpenDialog(ActiveDialog::FilenameToTag) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::Num3, action: ShortcutAction::OpenDialog(ActiveDialog::FilenameToFilename) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::Num4, action: ShortcutAction::OpenDialog(ActiveDialog::TextToTag) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::Num5, action: ShortcutAction::OpenDialog(ActiveDialog::TagToTag) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::Num6, action: ShortcutAction::OpenActionGroups },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT_SHIFT, key: Key::Num6, action: ShortcutAction::OpenQuickAction },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::T, action: ShortcutAction::OpenExtendedTags },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::ArrowUp, action: ShortcutAction::MoveRowsUp },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::ArrowDown, action: ShortcutAction::MoveRowsDown },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::PageUp, action: ShortcutAction::MoveRowsTop },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::ALT, key: Key::PageDown, action: ShortcutAction::MoveRowsBottom },
    ShortcutBinding { scope: ShortcutScope::Always, mods: ModMask::NONE, key: Key::F5, action: ShortcutAction::RefreshWorkspace },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::CMD, key: Key::Delete, action: ShortcutAction::DeleteFromDisk },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::NONE, key: Key::Delete, action: ShortcutAction::RemoveFromList },
    ShortcutBinding { scope: ShortcutScope::ListFocused, mods: ModMask::NONE, key: Key::F2, action: ShortcutAction::StartInlineEdit },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num1, action: ShortcutAction::LaunchExternalTool(0) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num2, action: ShortcutAction::LaunchExternalTool(1) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num3, action: ShortcutAction::LaunchExternalTool(2) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num4, action: ShortcutAction::LaunchExternalTool(3) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num5, action: ShortcutAction::LaunchExternalTool(4) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num6, action: ShortcutAction::LaunchExternalTool(5) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num7, action: ShortcutAction::LaunchExternalTool(6) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num8, action: ShortcutAction::LaunchExternalTool(7) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num9, action: ShortcutAction::LaunchExternalTool(8) },
    ShortcutBinding { scope: ShortcutScope::NotTyping, mods: ModMask::CMD, key: Key::Num0, action: ShortcutAction::LaunchExternalTool(9) },
];

impl KrateApp {
    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let wants_kb = ctx.egui_wants_keyboard_input();
        let no_dialog = self.dialogs.active == ActiveDialog::None;
        let inline_free = self.table.inline_edit.is_none();
        let list_focused = !wants_kb && no_dialog && inline_free;

        let triggered: Vec<ShortcutAction> = ctx.input(|i| {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;

            SHORTCUTS
                .iter()
                .filter(|b| {
                    let scope_ok = match b.scope {
                        ShortcutScope::Always => true,
                        ShortcutScope::NotTyping => !wants_kb,
                        ShortcutScope::ListFocused => list_focused,
                        ShortcutScope::NoDialogInlineFree => no_dialog && inline_free,
                    };
                    scope_ok
                        && b.mods.cmd == cmd
                        && b.mods.shift == shift
                        && b.mods.alt == alt
                        && i.key_pressed(b.key)
                })
                .map(|b| b.action)
                .collect()
        });

        for act in triggered {
            self.dispatch_shortcut_action(act, ctx);
        }
    }

    fn cycle_focus_pane(&mut self, forward: bool, ctx: &egui::Context) {
        let mut zones = vec![FocusZone::Table];
        if self.settings.ui.show_tag_panel {
            zones.push(FocusZone::TagPanel);
        }
        if self.settings.ui.show_filter_bar {
            zones.push(FocusZone::FilterBar);
        }
        let cur_idx = zones
            .iter()
            .position(|&z| z == self.active_focus_zone)
            .unwrap_or(0);
        let next_idx = if forward {
            (cur_idx + 1) % zones.len()
        } else {
            (cur_idx + zones.len() - 1) % zones.len()
        };
        let next = zones[next_idx];
        self.active_focus_zone = next;
        match next {
            FocusZone::Table => {
                ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
            }
            FocusZone::TagPanel => {
                self.editor.focus_first_requested = true;
            }
            FocusZone::FilterBar => {
                self.filter_focus_requested = true;
            }
        }
    }

    fn dispatch_shortcut_action(&mut self, action: ShortcutAction, ctx: &egui::Context) {
        match action {
            ShortcutAction::SaveAll => self.save_dirty_tracks(false),
            ShortcutAction::StripAllTags => self.strip_all_tags_selected(),
            ShortcutAction::ReadSelectedTags => self.read_selected_tags(),
            ShortcutAction::OpenFolder => self.open_folder_dialog(false),
            ShortcutAction::AddFolder => self.open_folder_dialog(true),
            ShortcutAction::OpenOptions => self.dialogs.active = ActiveDialog::Options,
            ShortcutAction::OpenFavoriteDir => self.open_favorite_directory(),
            ShortcutAction::AddCoverDialog => self.replace_selected_cover_from_dialog(true),
            ShortcutAction::OpenManageCovers => self.open_manage_covers_dialog(),
            ShortcutAction::ToggleTagPanel => {
                self.settings.ui.show_tag_panel = !self.settings.ui.show_tag_panel;
            }
            ShortcutAction::OpenFind => {
                self.dialogs.find.focus_requested = true;
                self.dialogs.find.status_note = None;
                self.dialogs.active = ActiveDialog::Find;
            }
            ShortcutAction::ToggleFilterBar => {
                self.settings.ui.show_filter_bar = !self.settings.ui.show_filter_bar;
                if self.settings.ui.show_filter_bar {
                    self.filter_focus_requested = true;
                    self.active_focus_zone = FocusZone::FilterBar;
                } else if self.active_focus_zone == FocusZone::FilterBar {
                    self.active_focus_zone = FocusZone::Table;
                }
                self.ws.view_dirty = true;
            }
            ShortcutAction::NextFocusPane => self.cycle_focus_pane(true, ctx),
            ShortcutAction::PrevFocusPane => self.cycle_focus_pane(false, ctx),
            ShortcutAction::OpenExport => {
                self.dialogs.export.tab = 1;
                self.dialogs.active = ActiveDialog::Export;
            }
            ShortcutAction::OpenTagSources => self.open_musicbrainz_dialog(),
            ShortcutAction::OpenTrackNumbering => {
                self.dialogs.active = ActiveDialog::TrackNumbering;
            }
            ShortcutAction::SavePlaylistQuick => self.save_playlist_quick(false),
            ShortcutAction::BatchGeneratePlaylists => self.batch_generate_playlists_selected(),
            ShortcutAction::CopyTags => self.copy_tags_selected(),
            ShortcutAction::CutTags => self.cut_tags_selected(),
            ShortcutAction::PasteTags => self.paste_tags_selected(),
            ShortcutAction::CopyFilesTo => self.copy_or_move_selected(true),
            ShortcutAction::MoveFilesTo => self.copy_or_move_selected(false),
            ShortcutAction::SelectAll => {
                self.ws.select_all_visible();
                self.invalidate_selection_caches();
            }
            ShortcutAction::InvertSelection => {
                self.ws.invert_selection();
                self.invalidate_selection_caches();
            }
            ShortcutAction::UnselectAll => {
                self.ws.unselect_all();
                self.invalidate_selection_caches();
            }
            ShortcutAction::Undo => self.undo(),
            ShortcutAction::Redo => self.redo(),
            ShortcutAction::OpenDialog(dlg) => self.dialogs.active = dlg,
            ShortcutAction::OpenActionGroups => self.open_action_groups_dialog(),
            ShortcutAction::OpenQuickAction => self.open_quick_action_dialog(),
            ShortcutAction::OpenExtendedTags => self.open_extended_tags_dialog(),
            ShortcutAction::MoveRowsUp => {
                self.ws.move_selected_rows(-1);
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
            ShortcutAction::MoveRowsDown => {
                self.ws.move_selected_rows(1);
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
            ShortcutAction::MoveRowsTop => {
                self.ws.move_selected_to_top();
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
            ShortcutAction::MoveRowsBottom => {
                self.ws.move_selected_to_bottom();
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
            ShortcutAction::RefreshWorkspace => self.refresh_workspace(),
            ShortcutAction::DeleteFromDisk => self.request_delete_selected(),
            ShortcutAction::RemoveFromList => self.remove_selected_from_list(),
            ShortcutAction::StartInlineEdit => {
                if let Some(first) = self.ws.selected_tracks_in_display_order().first() {
                    let id = first.id;
                    let field = self.table.last_clicked_edit_field.clone();
                    self.start_inline_edit(id, &field);
                }
            }
            ShortcutAction::LaunchExternalTool(idx) => self.launch_external_tool(idx),
        }
    }
}
