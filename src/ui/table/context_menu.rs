use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::{FieldKey, Track};
use crate::core::settings::{ColumnDef, ExternalToolDef};
use crate::ui::KrateApp;

pub(super) enum RowContextAction {
    PreviewInternal(u64),
    PlayExternal(u64),
    OpenFolder(u64),
    LaunchTool(u64, usize),
    EditCell(u64, String),
    MoveUp(u64),
    MoveDown(u64),
    RemoveFromList(u64),
    ExtendedTags(u64),
    CopyTags(u64),
    CutTags(u64),
    PasteTags(u64),
    SaveOne(u64),
    RevertOne(u64),
    CopyTo(u64),
    MoveTo(u64),
    StripTags(u64),
    OptimizeFlac(u64),
    DeleteFile(u64),
}

pub(super) fn render_row_context_menu(
    ui: &mut egui::Ui,
    s: &Strings,
    track: &Track,
    all_cols: &[ColumnDef],
    external_tools: &[ExternalToolDef],
    context_action: &mut Option<RowContextAction>,
) {
    let track_id = track.id;

    if ui.button(s.table_ctx_preview).clicked() {
        *context_action = Some(RowContextAction::PreviewInternal(track_id));
        ui.close();
    }
    if ui.button(s.table_ctx_external).clicked() {
        *context_action = Some(RowContextAction::PlayExternal(track_id));
        ui.close();
    }
    if ui.button(s.table_ctx_open_folder).clicked() {
        *context_action = Some(RowContextAction::OpenFolder(track_id));
        ui.close();
    }
    if !external_tools.is_empty() {
        ui.menu_button("Tools", |ui| {
            for (t_idx, tool) in external_tools.iter().enumerate() {
                if ui.button(&tool.name).clicked() {
                    *context_action = Some(RowContextAction::LaunchTool(track_id, t_idx));
                    ui.close();
                }
            }
        });
    }
    ui.separator();
    if ui.button(s.table_ctx_extended).clicked() {
        *context_action = Some(RowContextAction::ExtendedTags(track_id));
        ui.close();
    }
    ui.menu_button(s.table_ctx_edit_inline, |ui| {
        for field in [
            FieldKey::Title,
            FieldKey::Artist,
            FieldKey::Album,
            FieldKey::Composer,
            FieldKey::Year,
            FieldKey::Track,
            FieldKey::Genre,
        ] {
            if ui.button(s.field_label(field)).clicked() {
                *context_action = Some(RowContextAction::EditCell(
                    track_id,
                    field.label().to_ascii_uppercase(),
                ));
                ui.close();
            }
        }
        for col_def in all_cols.iter().filter(|c| c.visible) {
            if let Some(ef) = col_def.edit_field.as_deref()
                && FieldKey::from_name(ef).is_none()
            {
                let upper = ef.trim().to_ascii_uppercase();
                if !upper.is_empty() && ui.button(&col_def.name).clicked() {
                    *context_action = Some(RowContextAction::EditCell(track_id, upper));
                    ui.close();
                }
            }
        }
    });
    ui.separator();
    if ui.button("Move Up (Alt+Up)").clicked() {
        *context_action = Some(RowContextAction::MoveUp(track_id));
        ui.close();
    }
    if ui.button("Move Down (Alt+Down)").clicked() {
        *context_action = Some(RowContextAction::MoveDown(track_id));
        ui.close();
    }
    if ui.button("Remove from List (Del)").clicked() {
        *context_action = Some(RowContextAction::RemoveFromList(track_id));
        ui.close();
    }
    ui.separator();
    if ui.button(s.table_ctx_copy_tags).clicked() {
        *context_action = Some(RowContextAction::CopyTags(track_id));
        ui.close();
    }
    if ui.button(s.table_ctx_cut_tags).clicked() {
        *context_action = Some(RowContextAction::CutTags(track_id));
        ui.close();
    }
    if ui.button(s.table_ctx_paste_tags).clicked() {
        *context_action = Some(RowContextAction::PasteTags(track_id));
        ui.close();
    }
    ui.separator();
    if ui
        .add_enabled(track.is_dirty(), egui::Button::new(s.table_ctx_save_track))
        .clicked()
    {
        *context_action = Some(RowContextAction::SaveOne(track_id));
        ui.close();
    }
    if ui
        .add_enabled(
            track.is_dirty(),
            egui::Button::new(s.table_ctx_revert_track),
        )
        .clicked()
    {
        *context_action = Some(RowContextAction::RevertOne(track_id));
        ui.close();
    }
    ui.separator();
    if ui.button(s.table_ctx_copy_to).clicked() {
        *context_action = Some(RowContextAction::CopyTo(track_id));
        ui.close();
    }
    if ui.button(s.table_ctx_move_to).clicked() {
        *context_action = Some(RowContextAction::MoveTo(track_id));
        ui.close();
    }
    if ui.button(s.table_ctx_strip_tags).clicked() {
        *context_action = Some(RowContextAction::StripTags(track_id));
        ui.close();
    }
    ui.menu_button("Utils", |ui| {
        if ui.button("Optimize FLAC (4 KB padding)").clicked() {
            *context_action = Some(RowContextAction::OptimizeFlac(track_id));
            ui.close();
        }
    });
    if ui.button(s.table_ctx_delete_file).clicked() {
        *context_action = Some(RowContextAction::DeleteFile(track_id));
        ui.close();
    }
}

fn select_single_row(app: &mut KrateApp, id: u64, sync_editor: bool) {
    app.ws.selected_ids.clear();
    app.ws.selected_ids.insert(id);
    if sync_editor {
        app.editor_sync_needed = true;
    }
}

fn ensure_row_in_selection(app: &mut KrateApp, id: u64, sync_editor: bool) {
    if !app.ws.selected_ids.contains(&id) {
        select_single_row(app, id, sync_editor);
    }
}

pub(super) fn handle_row_context_action(app: &mut KrateApp, s: &Strings, act: RowContextAction) {
    match act {
        RowContextAction::PreviewInternal(id) => {
            select_single_row(app, id, true);
            app.preview_selected_internally();
        }
        RowContextAction::PlayExternal(id) => {
            select_single_row(app, id, true);
            app.open_selected_in_player();
        }
        RowContextAction::OpenFolder(id) => {
            if let Some(tr) = app.ws.track_by_id(id)
                && let Some(parent) = tr.path.parent()
                && let Err(e) = open::that(parent)
            {
                tracing::warn!(dir = %parent.display(), error = %e, "Failed opening track parent folder");
                app.status_message = format!("Failed to open folder: {e}");
            }
        }
        RowContextAction::LaunchTool(id, tool_idx) => {
            ensure_row_in_selection(app, id, false);
            app.launch_external_tool(tool_idx);
        }
        RowContextAction::EditCell(id, field_name) => {
            select_single_row(app, id, true);
            app.last_clicked_edit_field = field_name.clone();
            app.start_inline_edit(id, &field_name);
        }
        RowContextAction::MoveUp(id) => {
            ensure_row_in_selection(app, id, true);
            app.ws.move_selected_rows(-1);
            app.ui_rev = app.ui_rev.wrapping_add(1);
        }
        RowContextAction::MoveDown(id) => {
            ensure_row_in_selection(app, id, true);
            app.ws.move_selected_rows(1);
            app.ui_rev = app.ui_rev.wrapping_add(1);
        }
        RowContextAction::RemoveFromList(id) => {
            ensure_row_in_selection(app, id, false);
            app.remove_selected_from_list();
        }
        RowContextAction::ExtendedTags(id) => {
            ensure_row_in_selection(app, id, true);
            app.open_extended_tags_dialog();
        }
        RowContextAction::CopyTags(id) => {
            ensure_row_in_selection(app, id, true);
            app.copy_tags_selected();
        }
        RowContextAction::CutTags(id) => {
            ensure_row_in_selection(app, id, true);
            app.cut_tags_selected();
        }
        RowContextAction::PasteTags(id) => {
            ensure_row_in_selection(app, id, true);
            app.paste_tags_selected();
        }
        RowContextAction::SaveOne(id) => {
            select_single_row(app, id, false);
            app.save_dirty_tracks(true);
        }
        RowContextAction::RevertOne(id) => {
            let before = app.ws.capture_snapshots(&[id]);
            let Some(tr) = app.ws.track_by_id_mut(id) else {
                tracing::warn!(track_id = id, "RevertOne target track not found");
                return;
            };
            tr.revert_all();
            app.ws.push_tag_history(s.hist_revert_track, before, None);
            app.editor_sync_needed = true;
            app.ws.view_dirty = true;
            app.ws.sort_needed = true;
        }
        RowContextAction::CopyTo(id) => {
            ensure_row_in_selection(app, id, true);
            app.copy_or_move_selected(true);
        }
        RowContextAction::MoveTo(id) => {
            ensure_row_in_selection(app, id, true);
            app.copy_or_move_selected(false);
        }
        RowContextAction::StripTags(id) => {
            ensure_row_in_selection(app, id, true);
            app.strip_all_tags_selected();
        }
        RowContextAction::OptimizeFlac(id) => {
            ensure_row_in_selection(app, id, true);
            app.optimize_flac_selected();
        }
        RowContextAction::DeleteFile(id) => {
            ensure_row_in_selection(app, id, true);
            app.request_delete_selected();
        }
    }
}

