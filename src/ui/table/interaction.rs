use std::collections::HashMap;
use std::time::Instant;

use eframe::egui;

use crate::ui::KrateApp;

#[derive(Debug, Clone)]
pub struct InlineCellEdit {
    pub track_id: u64,
    pub field_name: String,
    pub buffer: String,
    pub just_started: bool,
}

/// Caches formatted custom-column cell text across frames so template evaluation and
/// disk-backed tokens (`%_md5%`, `%_tag_size%`, `%_cover_*%`) do not run at 60 FPS.
#[derive(Debug, Clone, Default)]
pub struct TableCellCache {
    pub rev: (u64, u64, usize, u64),
    pub entries: HashMap<(u64, usize), (usize, String, bool)>,
}

impl TableCellCache {
    pub fn ensure_rev(&mut self, rev: (u64, u64, usize, u64)) {
        if self.rev != rev || self.entries.len() > 2048 {
            self.rev = rev;
            self.entries.clear();
        }
    }
}

#[derive(Debug, Clone)]
pub struct TableInteractionState {
    pub inline_edit: Option<InlineCellEdit>,
    pub row_pressed_on_down: bool,
    pub last_clicked_cell: Option<(u64, usize)>,
    pub armed_inline_edit_cell: Option<(u64, usize, String)>,
    pub dragging_col_id: Option<String>,
    pub last_clicked_edit_field: String,
    pub cell_cache: TableCellCache,
    pub pending_filter_refresh: Option<Instant>,
    pub filter_bar_width_cache: Option<(usize, usize, bool, &'static str, f32, f32)>,
}

impl Default for TableInteractionState {
    fn default() -> Self {
        Self {
            inline_edit: None,
            row_pressed_on_down: false,
            last_clicked_cell: None,
            armed_inline_edit_cell: None,
            dragging_col_id: None,
            last_clicked_edit_field: "TITLE".to_string(),
            cell_cache: TableCellCache::default(),
            pending_filter_refresh: None,
            filter_bar_width_cache: None,
        }
    }
}

impl TableInteractionState {
    pub fn clear_cell_arm(&mut self) {
        self.last_clicked_cell = None;
        self.armed_inline_edit_cell = None;
    }

    pub fn reset_for_double_click(&mut self) {
        self.armed_inline_edit_cell = None;
        self.last_clicked_cell = None;
        self.row_pressed_on_down = false;
    }
}

pub(super) struct RowClickEvent {
    pub vis_idx: usize,
    pub track_id: u64,
    pub ctrl: bool,
    pub shift: bool,
    pub col_i: Option<usize>,
    pub col_field: Option<String>,
}

pub(super) struct TableInputSnapshot {
    pub ctrl_held: bool,
    pub shift_held: bool,
    pub primary_pressed: bool,
    pub primary_released: bool,
    pub pointer_pos: Option<egui::Pos2>,
    pub arrow_move: Option<(isize, bool)>,
}

pub(super) fn read_table_input(ctx: &egui::Context, inline_editing: bool) -> TableInputSnapshot {
    let wants_kb = ctx.egui_wants_keyboard_input();
    ctx.input(|i| {
        let arrow_move = if !wants_kb && !inline_editing && !i.modifiers.command {
            if i.key_pressed(egui::Key::ArrowDown) {
                Some((1isize, i.modifiers.shift))
            } else if i.key_pressed(egui::Key::ArrowUp) {
                Some((-1isize, i.modifiers.shift))
            } else {
                None
            }
        } else {
            None
        };
        TableInputSnapshot {
            ctrl_held: i.modifiers.command,
            shift_held: i.modifiers.shift,
            primary_pressed: i.pointer.button_pressed(egui::PointerButton::Primary),
            primary_released: i.pointer.button_released(egui::PointerButton::Primary),
            pointer_pos: i.pointer.interact_pos().or(i.pointer.hover_pos()),
            arrow_move,
        }
    })
}

pub(super) fn is_inline_editable_cell_field(field_upper: &str) -> bool {
    !field_upper.is_empty() && (!field_upper.starts_with('_') || field_upper == "_FILENAME")
}

pub(super) fn handle_row_selection(
    app: &mut KrateApp,
    ctx: &egui::Context,
    vis_idx: usize,
    track_id: u64,
    ctrl: bool,
    shift: bool,
) {
    let changing_away = ctrl
        || shift
        || !app.ws.selected_ids.contains(&track_id)
        || app.ws.selected_ids.len() > 1;
    let act = crate::ui::PendingSelectionAction::SelectRow {
        vis_idx,
        track_id,
        ctrl,
        shift,
    };
    if changing_away {
        app.request_selection_action(act);
    } else {
        app.execute_pending_selection_action(act);
    }
    ctx.request_repaint();
}

pub(super) fn apply_row_pointer_events(
    app: &mut KrateApp,
    ctx: &egui::Context,
    was_pressed_on_down: bool,
    primary_released: bool,
    double_clicked_id: Option<u64>,
    pressed_row: Option<RowClickEvent>,
    released_click_row: Option<RowClickEvent>,
) {
    if let Some(id) = double_clicked_id {
        let same_sole = app.ws.selected_ids.len() == 1 && app.ws.selected_ids.contains(&id);
        let act = crate::ui::PendingSelectionAction::DoubleClick { track_id: id };
        if same_sole {
            app.execute_pending_selection_action(act);
        } else {
            app.request_selection_action(act);
        }
        ctx.request_repaint();
        return;
    }

    if let Some(ev) = pressed_row {
        app.table.row_pressed_on_down = !primary_released;
        let sole_selected =
            app.ws.selected_ids.len() == 1 && app.ws.selected_ids.contains(&ev.track_id);
        let same_cell = ev
            .col_i
            .is_some_and(|ci| app.table.last_clicked_cell == Some((ev.track_id, ci)));
        if sole_selected
            && same_cell
            && !ev.ctrl
            && !ev.shift
            && let Some(ci) = ev.col_i
            && let Some(ref fk) = ev.col_field
            && is_inline_editable_cell_field(fk)
        {
            app.table.armed_inline_edit_cell = Some((ev.track_id, ci, fk.clone()));
        } else {
            app.table.armed_inline_edit_cell = None;
            if !sole_selected || ev.ctrl || ev.shift {
                app.table.last_clicked_cell = None;
            }
        }
        if let Some(fk) = ev.col_field {
            app.table.last_clicked_edit_field = fk;
        }
        if !sole_selected || ev.ctrl || ev.shift {
            handle_row_selection(app, ctx, ev.vis_idx, ev.track_id, ev.ctrl, ev.shift);
        }
    } else if primary_released {
        app.table.row_pressed_on_down = false;
    }

    if let Some(ev) = released_click_row {
        if let Some((armed_id, armed_col, armed_field)) = app.table.armed_inline_edit_cell.take()
            && armed_id == ev.track_id
            && Some(armed_col) == ev.col_i
            && !ev.ctrl
            && !ev.shift
        {
            app.table.last_clicked_cell = None;
            app.start_inline_edit(ev.track_id, &armed_field);
        } else {
            if !was_pressed_on_down {
                handle_row_selection(app, ctx, ev.vis_idx, ev.track_id, ev.ctrl, ev.shift);
            }
            if let Some(fk) = ev.col_field {
                app.table.last_clicked_edit_field = fk;
            }
            app.table.last_clicked_cell = if !ev.ctrl && !ev.shift {
                ev.col_i.map(|ci| (ev.track_id, ci))
            } else {
                None
            };
        }
    } else if primary_released {
        app.table.armed_inline_edit_cell = None;
    }
}

#[cfg(test)]
mod tests {
    use super::is_inline_editable_cell_field;

    #[test]
    fn inline_editable_cell_field_allows_tags_and_filename_but_blocks_path_and_technical() {
        assert!(is_inline_editable_cell_field("TITLE"));
        assert!(is_inline_editable_cell_field("ARTIST"));
        assert!(is_inline_editable_cell_field("_FILENAME"));
        assert!(!is_inline_editable_cell_field("_PATH"));
        assert!(!is_inline_editable_cell_field("_DIRECTORY"));
        assert!(!is_inline_editable_cell_field("_FOLDERPATH"));
        assert!(!is_inline_editable_cell_field("_LENGTH"));
        assert!(!is_inline_editable_cell_field("_BITRATE"));
        assert!(!is_inline_editable_cell_field("_CODEC"));
        assert!(!is_inline_editable_cell_field(""));
    }
}
