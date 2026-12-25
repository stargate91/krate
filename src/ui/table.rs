use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::i18n::Strings;
use crate::core::model::{FieldKey, Track};
use crate::core::pattern::format_track_template;
use crate::core::settings::{ColumnDef, ColumnId};
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, draw_inline_icon, icon_button, small_icon_button};

pub fn show_table_panel(app: &mut KrateApp, ui: &mut egui::Ui) {
    let s = app.strings();
    let mut inline_commit = false;
    let mut inline_cancel = false;

    egui::CentralPanel::default().show(ui, |ui| {
        if app.settings.show_filter_bar {
            ui.horizontal(|ui| {
                draw_inline_icon(ui, IconKind::Search, 14.0, ui.visuals().weak_text_color());
                ui.label(s.table_filter_label);
                let edit = egui::TextEdit::singleline(&mut app.filter_query)
                    .desired_width(250.0)
                    .hint_text(s.table_filter_hint);
                let resp = ui.add(edit);
                if app.filter_focus_requested {
                    resp.request_focus();
                    app.filter_focus_requested = false;
                }
                if resp.changed() && app.settings.filter_auto_apply {
                    app.view_dirty = true;
                }
                if resp.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                    app.settings.record_filter_history(&app.filter_query);
                    app.view_dirty = true;
                }
                resp.on_hover_text(s.table_filter_tooltip);

                if !app.settings.filter_history.is_empty() {
                    let mut picked_hist: Option<String> = None;
                    ui.menu_button("v", |ui| {
                        let hist = app.settings.filter_history.clone();
                        for h in hist {
                            if ui.button(&h).clicked() {
                                picked_hist = Some(h);
                                ui.close();
                            }
                        }
                    })
                    .response
                    .on_hover_text("Filter history");
                    if let Some(h) = picked_hist {
                        app.filter_query = h;
                        app.view_dirty = true;
                    }
                }

                if !app.filter_query.is_empty()
                    && small_icon_button(ui, IconKind::Clear, true)
                        .on_hover_text(s.table_clear_filter)
                        .clicked()
                {
                    app.filter_query.clear();
                    app.view_dirty = true;
                }

                if ui
                    .checkbox(&mut app.settings.filter_auto_apply, "Auto")
                    .on_hover_text("Apply filter as you type (uncheck to apply on Enter)")
                    .changed()
                    && app.settings.filter_auto_apply
                {
                    app.view_dirty = true;
                }

                ui.separator();
                if ui
                    .checkbox(&mut app.settings.show_only_dirty, s.table_modified_only)
                    .changed()
                {
                    app.view_dirty = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {}{}",
                            app.visible_indices.len(),
                            s.table_matches_word,
                            if app.manual_order_mode { " [Manual]" } else { "" }
                        ))
                        .small()
                        .color(ui.visuals().weak_text_color()),
                    );
                });
            });

            ui.separator();
        }

        if app.tracks.is_empty() && !app.worker_status.scanning {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(60.0);
                    ui.heading(s.table_empty_heading);
                    ui.add_space(8.0);
                    ui.label(s.table_empty_body);
                    ui.add_space(12.0);
                    if icon_button(ui, IconKind::Folder, s.table_open_folder, true, false).clicked()
                    {
                        app.open_folder_dialog(false);
                    }
                });
            });
            return;
        }

        let visible_cols: Vec<ColumnDef> = app
            .settings
            .column_defs
            .iter()
            .filter(|c| c.visible)
            .cloned()
            .collect();

        if visible_cols.is_empty() {
            ui.label(s.table_all_cols_hidden);
            return;
        }

        let row_count = app.visible_indices.len();
        let mut clicked_row: Option<(usize, u64, bool, bool, Option<String>)> = None;
        let mut double_clicked_id: Option<u64> = None;
        let mut context_action: Option<RowContextAction> = None;
        let mut new_sort_col: Option<ColumnDef> = None;

        let wants_kb = ui.ctx().egui_wants_keyboard_input();
        let (ctrl_held, shift_held, arrow_move) = ui.ctx().input(|i| {
            let arrow = if !wants_kb && app.inline_edit.is_none() && !i.modifiers.command {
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
            (i.modifiers.command, i.modifiers.shift, arrow)
        });

        if let Some((delta, shift_arrow)) = arrow_move
            && row_count > 0
        {
            let prev_sel = app.selected_ids.clone();
            let cur = app.selection_anchor_vis_idx.unwrap_or(0) as isize;
            let next = (cur + delta).clamp(0, (row_count - 1) as isize) as usize;
            let id = app.tracks[app.visible_indices[next]].id;
            if shift_arrow {
                app.selected_ids.insert(id);
                app.selection_anchor_vis_idx = Some(next);
            } else {
                app.selected_ids.clear();
                app.selected_ids.insert(id);
                app.selection_anchor_vis_idx = Some(next);
            }
            app.on_selection_changed(&prev_sel);
            app.scroll_to_vis_idx = Some(next);
            app.cover_texture = None;
            app.editor_sync_needed = true;
        }

        let mut table = TableBuilder::new(ui)
            .id_salt("tracks_table")
            .striped(app.settings.show_grid_lines)
            .resizable(true)
            .sense(egui::Sense::click())
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center));

        if let Some(scroll_row) = app.scroll_to_vis_idx.take() {
            table = table.scroll_to_row(scroll_row, None);
        }

        for (idx, col_def) in visible_cols.iter().enumerate() {
            let is_last = idx + 1 == visible_cols.len();
            let col = if col_def.builtin_id == Some(ColumnId::Dirty) {
                Column::exact(col_def.width).clip(true)
            } else if is_last {
                Column::remainder().at_least(60.0).clip(true)
            } else {
                Column::initial(col_def.width).at_least(40.0).clip(true)
            };
            table = table.column(col);
        }

        let dirty_color = egui::Color32::from_rgb(235, 165, 50);
        let error_color = egui::Color32::from_rgb(225, 80, 80);

        let mut inline_edit = app.inline_edit.take();
        let mut resized_widths: Vec<(String, f32)> = Vec::new();
        let col_count = visible_cols.len();

        table
            .header(24.0, |mut header| {
                for (c_idx, col_def) in visible_cols.iter().enumerate() {
                    let (col_rect, _) = header.col(|ui| {
                        let arrow = if !app.manual_order_mode {
                            if let Some((pos, spec)) = app
                                .sort_stack
                                .iter()
                                .enumerate()
                                .find(|(_, sp)| sp.column_id == col_def.id)
                            {
                                let dir = if spec.ascending { "v" } else { "^" };
                                if app.sort_stack.len() > 1 {
                                    format!(" [{}{}]", pos + 1, dir)
                                } else {
                                    format!(" [{dir}]")
                                }
                            } else {
                                String::new()
                            }
                        } else {
                            String::new()
                        };
                        let col_title = col_def
                            .builtin_id
                            .map(|id| s.column_label(id).to_string())
                            .unwrap_or_else(|| col_def.name.clone());
                        let label = format!("{col_title}{arrow}");
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new(label).strong())
                                    .frame(false),
                            )
                            .on_hover_text("Click to sort, Shift+Click to add secondary sort level")
                            .clicked()
                        {
                            new_sort_col = Some(col_def.clone());
                        }
                    });
                    if c_idx + 1 < col_count
                        && col_def.builtin_id != Some(ColumnId::Dirty)
                        && (col_rect.width() - col_def.width).abs() > 1.5
                    {
                        resized_widths.push((col_def.id.clone(), col_rect.width().max(40.0)));
                    }
                }
            })
            .body(|body| {
                body.rows(24.0, row_count, |mut row| {
                    let vis_idx = row.index();
                    let track_idx = app.visible_indices[vis_idx];
                    let track = &app.tracks[track_idx];
                    let track_id = track.id;
                    let is_selected = app.selected_ids.contains(&track_id);
                    row.set_selected(is_selected);

                    let mut clicked_col_field: Option<String> = None;

                    for col_def in &visible_cols {
                        let edit_field_upper = col_def
                            .edit_field
                            .as_deref()
                            .map(|f| f.trim().to_ascii_uppercase())
                            .filter(|f| !f.is_empty());
                        let col_resp = row.col(|ui| {
                            if let Some(edit) = inline_edit.as_mut()
                                && edit.track_id == track_id
                                && edit_field_upper.as_deref() == Some(edit.field_name.as_str())
                            {
                                let te = ui.add(
                                    egui::TextEdit::singleline(&mut edit.buffer)
                                        .desired_width(f32::INFINITY),
                                );
                                if edit.just_started {
                                    te.request_focus();
                                    edit.just_started = false;
                                }
                                let enter = te.lost_focus()
                                    && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
                                let esc = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
                                if enter || (te.lost_focus() && !esc) {
                                    inline_commit = true;
                                } else if esc {
                                    inline_cancel = true;
                                }
                            } else {
                                render_dynamic_cell(
                                    ui,
                                    s,
                                    track,
                                    vis_idx,
                                    row_count,
                                    col_def,
                                    dirty_color,
                                    error_color,
                                );
                            }
                        });
                        if col_resp.1.hovered()
                            && let Some(ef) = edit_field_upper
                        {
                            clicked_col_field = Some(ef);
                        }
                    }

                    let resp = row.response();
                    if resp.clicked() {
                        clicked_row = Some((
                            vis_idx,
                            track_id,
                            ctrl_held,
                            shift_held,
                            clicked_col_field,
                        ));
                    }
                    if resp.double_clicked() {
                        double_clicked_id = Some(track_id);
                    }
                    resp.context_menu(|ui| {
                        if ui.button(s.table_ctx_preview).clicked() {
                            context_action = Some(RowContextAction::PreviewInternal(track_id));
                            ui.close();
                        }
                        if ui.button(s.table_ctx_external).clicked() {
                            context_action = Some(RowContextAction::PlayExternal(track_id));
                            ui.close();
                        }
                        if ui.button(s.table_ctx_open_folder).clicked() {
                            context_action = Some(RowContextAction::OpenFolder(track_id));
                            ui.close();
                        }
                        if !app.settings.external_tools.is_empty() {
                            ui.menu_button("Tools", |ui| {
                                for (t_idx, tool) in app.settings.external_tools.iter().enumerate() {
                                    if ui.button(&tool.name).clicked() {
                                        context_action = Some(RowContextAction::LaunchTool(track_id, t_idx));
                                        ui.close();
                                    }
                                }
                            });
                        }
                        ui.separator();
                        if ui.button(s.table_ctx_extended).clicked() {
                            context_action = Some(RowContextAction::ExtendedTags(track_id));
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
                                    context_action = Some(RowContextAction::EditCell(
                                        track_id,
                                        field.label().to_ascii_uppercase(),
                                    ));
                                    ui.close();
                                }
                            }
                            for col_def in &visible_cols {
                                if let Some(ef) = col_def.edit_field.as_deref()
                                    && FieldKey::from_name(ef).is_none()
                                {
                                    let upper = ef.trim().to_ascii_uppercase();
                                    if !upper.is_empty() && ui.button(&col_def.name).clicked() {
                                        context_action =
                                            Some(RowContextAction::EditCell(track_id, upper));
                                        ui.close();
                                    }
                                }
                            }
                        });
                        ui.separator();
                        if ui.button("Move Up (Alt+Up)").clicked() {
                            context_action = Some(RowContextAction::MoveUp(track_id));
                            ui.close();
                        }
                        if ui.button("Move Down (Alt+Down)").clicked() {
                            context_action = Some(RowContextAction::MoveDown(track_id));
                            ui.close();
                        }
                        if ui.button("Remove from List (Del)").clicked() {
                            context_action = Some(RowContextAction::RemoveFromList(track_id));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(s.table_ctx_copy_tags).clicked() {
                            context_action = Some(RowContextAction::CopyTags(track_id));
                            ui.close();
                        }
                        if ui.button(s.table_ctx_cut_tags).clicked() {
                            context_action = Some(RowContextAction::CutTags(track_id));
                            ui.close();
                        }
                        if ui.button(s.table_ctx_paste_tags).clicked() {
                            context_action = Some(RowContextAction::PasteTags(track_id));
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .add_enabled(track.is_dirty(), egui::Button::new(s.table_ctx_save_track))
                            .clicked()
                        {
                            context_action = Some(RowContextAction::SaveOne(track_id));
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                track.is_dirty(),
                                egui::Button::new(s.table_ctx_revert_track),
                            )
                            .clicked()
                        {
                            context_action = Some(RowContextAction::RevertOne(track_id));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button(s.table_ctx_copy_to).clicked() {
                            context_action = Some(RowContextAction::CopyTo(track_id));
                            ui.close();
                        }
                        if ui.button(s.table_ctx_move_to).clicked() {
                            context_action = Some(RowContextAction::MoveTo(track_id));
                            ui.close();
                        }
                        if ui.button(s.table_ctx_strip_tags).clicked() {
                            context_action = Some(RowContextAction::StripTags(track_id));
                            ui.close();
                        }
                        ui.menu_button("Utils", |ui| {
                            if ui.button("Optimize FLAC (4 KB padding)").clicked() {
                                context_action = Some(RowContextAction::OptimizeFlac(track_id));
                                ui.close();
                            }
                        });
                        if ui.button(s.table_ctx_delete_file).clicked() {
                            context_action = Some(RowContextAction::DeleteFile(track_id));
                            ui.close();
                        }
                    });
                });
            });

        app.inline_edit = inline_edit;

        for (cid, new_w) in resized_widths {
            if let Some(def) = app.settings.column_defs.iter_mut().find(|c| c.id == cid) {
                def.width = new_w;
            }
        }

        if inline_commit {
            app.commit_inline_edit();
        } else if inline_cancel {
            app.inline_edit = None;
        }

        if let Some(col_def) = new_sort_col {
            app.push_sort_column(&col_def, shift_held);
        }

        if let Some((vis_idx, track_id, ctrl, shift, col_field)) = clicked_row {
            if let Some(fk) = col_field {
                app.last_clicked_edit_field = fk;
            }
            handle_row_selection(app, vis_idx, track_id, ctrl, shift);
        }

        if let Some(id) = double_clicked_id {
            app.selected_ids.clear();
            app.selected_ids.insert(id);
            app.editor_sync_needed = true;
            app.preview_selected_internally();
        }

        if let Some(act) = context_action {
            match act {
                RowContextAction::PreviewInternal(id) => {
                    app.selected_ids.clear();
                    app.selected_ids.insert(id);
                    app.editor_sync_needed = true;
                    app.preview_selected_internally();
                }
                RowContextAction::PlayExternal(id) => {
                    app.selected_ids.clear();
                    app.selected_ids.insert(id);
                    app.editor_sync_needed = true;
                    app.open_selected_in_player();
                }
                RowContextAction::OpenFolder(id) => {
                    if let Some(&idx) = app.track_index_by_id.get(&id)
                        && let Some(parent) = app.tracks[idx].path.parent()
                    {
                        let _ = open::that(parent);
                    }
                }
                RowContextAction::LaunchTool(id, tool_idx) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                    }
                    app.launch_external_tool(tool_idx);
                }
                RowContextAction::EditCell(id, field_name) => {
                    app.selected_ids.clear();
                    app.selected_ids.insert(id);
                    app.last_clicked_edit_field = field_name.clone();
                    app.editor_sync_needed = true;
                    app.start_inline_edit(id, &field_name);
                }
                RowContextAction::MoveUp(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.move_selected_rows(-1);
                }
                RowContextAction::MoveDown(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.move_selected_rows(1);
                }
                RowContextAction::RemoveFromList(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                    }
                    app.remove_selected_from_list();
                }
                RowContextAction::ExtendedTags(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.open_extended_tags_dialog();
                }
                RowContextAction::CopyTags(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.copy_tags_selected();
                }
                RowContextAction::CutTags(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.cut_tags_selected();
                }
                RowContextAction::PasteTags(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.paste_tags_selected();
                }
                RowContextAction::SaveOne(id) => {
                    app.selected_ids.clear();
                    app.selected_ids.insert(id);
                    app.save_dirty_tracks(true);
                }
                RowContextAction::RevertOne(id) => {
                    let before = app.capture_snapshots(&[id]);
                    if let Some(&idx) = app.track_index_by_id.get(&id) {
                        app.tracks[idx].revert_all();
                    }
                    app.push_tag_history(s.hist_revert_track, before, None);
                    app.editor_sync_needed = true;
                    app.view_dirty = true;
                    app.sort_needed = true;
                }
                RowContextAction::CopyTo(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.copy_or_move_selected(true);
                }
                RowContextAction::MoveTo(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.copy_or_move_selected(false);
                }
                RowContextAction::StripTags(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.strip_all_tags_selected();
                }
                RowContextAction::OptimizeFlac(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.optimize_flac_selected();
                }
                RowContextAction::DeleteFile(id) => {
                    if !app.selected_ids.contains(&id) {
                        app.selected_ids.clear();
                        app.selected_ids.insert(id);
                        app.editor_sync_needed = true;
                    }
                    app.request_delete_selected();
                }
            }
        }
    });
}

enum RowContextAction {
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

fn handle_row_selection(
    app: &mut KrateApp,
    vis_idx: usize,
    track_id: u64,
    ctrl: bool,
    shift: bool,
) {
    let prev_sel = app.selected_ids.clone();
    if shift {
        let anchor = app.selection_anchor_vis_idx.unwrap_or(vis_idx);
        let start = anchor.min(vis_idx);
        let end = anchor.max(vis_idx);
        if !ctrl {
            app.selected_ids.clear();
        }
        for i in start..=end {
            if let Some(&t_idx) = app.visible_indices.get(i) {
                app.selected_ids.insert(app.tracks[t_idx].id);
            }
        }
    } else if ctrl {
        if !app.selected_ids.remove(&track_id) {
            app.selected_ids.insert(track_id);
        }
        app.selection_anchor_vis_idx = Some(vis_idx);
    } else {
        app.selected_ids.clear();
        app.selected_ids.insert(track_id);
        app.selection_anchor_vis_idx = Some(vis_idx);
    }
    app.on_selection_changed(&prev_sel);
    app.cover_texture = None;
    app.editor_sync_needed = true;
}

fn render_dynamic_cell(
    ui: &mut egui::Ui,
    s: &Strings,
    track: &Track,
    vis_idx: usize,
    row_count: usize,
    col_def: &ColumnDef,
    dirty_color: egui::Color32,
    error_color: egui::Color32,
) {
    if let Some(builtin_id) = col_def.builtin_id {
        let def_pat = ColumnDef::from_builtin(builtin_id, true, col_def.width).value_pattern;
        if col_def.value_pattern == def_pat {
            render_cell(ui, s, track, builtin_id, dirty_color, error_color);
            return;
        }
    }

    let text = format_track_template(track, vis_idx + 1, row_count, &col_def.value_pattern, false);
    let dirty = col_def.edit_field.as_deref().is_some_and(|ef| {
        !ef.trim().is_empty() && track.current_tags.get_any(ef) != track.original_tags.get_any(ef)
    });
    let mut rt = egui::RichText::new(text);
    if col_def.numeric_sort {
        rt = rt.monospace();
    }
    if dirty {
        if let Some(ef) = col_def.edit_field.as_deref() {
            let orig = track.original_tags.get_any(ef);
            ui.label(rt.color(dirty_color))
                .on_hover_text(format!("{} \"{orig}\"", s.table_diff_original));
        } else {
            ui.label(rt.color(dirty_color));
        }
    } else {
        ui.label(rt);
    }
}

fn render_cell(
    ui: &mut egui::Ui,
    s: &Strings,
    track: &Track,
    col_id: ColumnId,
    dirty_color: egui::Color32,
    error_color: egui::Color32,
) {
    match col_id {
        ColumnId::Dirty => {
            if let Some(err) = &track.last_error {
                draw_inline_icon(ui, IconKind::Warning, 13.0, error_color).on_hover_text(err);
            } else if track.is_dirty() {
                let mut lines: Vec<String> = track
                    .diffs()
                    .into_iter()
                    .map(|d| {
                        format!(
                            "{}: \"{}\" -> \"{}\"",
                            s.field_label(d.field),
                            d.old_value,
                            d.new_value
                        )
                    })
                    .collect();
                for (name, old_val, new_val) in track.extra_diffs() {
                    lines.push(format!("{name}: \"{old_val}\" -> \"{new_val}\""));
                }
                if track.cover_edit.is_dirty() {
                    lines.push(s.table_diff_cover.to_string());
                }
                let tip = if lines.is_empty() {
                    s.table_diff_generic.to_string()
                } else {
                    format!("{}\n{}", s.table_diff_modified_hdr, lines.join("\n"))
                };
                draw_inline_icon(ui, IconKind::DirtyDot, 11.0, dirty_color).on_hover_text(tip);
            }
        }
        ColumnId::FileName => {
            ui.label(&track.file_name)
                .on_hover_text(track.path.display().to_string());
        }
        ColumnId::Title => render_tag_cell(ui, s, track, FieldKey::Title, dirty_color, false),
        ColumnId::Artist => render_tag_cell(ui, s, track, FieldKey::Artist, dirty_color, false),
        ColumnId::Album => render_tag_cell(ui, s, track, FieldKey::Album, dirty_color, false),
        ColumnId::AlbumArtist => {
            render_tag_cell(ui, s, track, FieldKey::AlbumArtist, dirty_color, false)
        }
        ColumnId::Composer => render_tag_cell(ui, s, track, FieldKey::Composer, dirty_color, false),
        ColumnId::Year => render_tag_cell(ui, s, track, FieldKey::Year, dirty_color, true),
        ColumnId::Track => {
            let text = track.current_tags.formatted_track();
            let dirty = track.is_field_dirty(FieldKey::Track)
                || track.is_field_dirty(FieldKey::TrackTotal);
            if dirty {
                let orig = track.original_tags.formatted_track();
                ui.label(egui::RichText::new(text).monospace().color(dirty_color))
                    .on_hover_text(format!("{} \"{orig}\"", s.table_diff_original));
            } else {
                ui.label(egui::RichText::new(text).monospace());
            }
        }
        ColumnId::Genre => render_tag_cell(ui, s, track, FieldKey::Genre, dirty_color, false),
        ColumnId::Duration => {
            ui.label(egui::RichText::new(track.properties.formatted_duration()).monospace());
        }
        ColumnId::Bitrate => {
            ui.label(egui::RichText::new(track.properties.formatted_bitrate()).monospace());
        }
        ColumnId::Format => {
            ui.label(&track.properties.format_name);
        }
        ColumnId::TagTypes => {
            ui.label(egui::RichText::new(&track.tag_summary).small());
        }
    }
}

fn render_tag_cell(
    ui: &mut egui::Ui,
    s: &Strings,
    track: &Track,
    key: FieldKey,
    dirty_color: egui::Color32,
    monospace: bool,
) {
    let val = track.current_tags.get(key);
    let mut rt = egui::RichText::new(val);
    if monospace {
        rt = rt.monospace();
    }
    if track.is_field_dirty(key) {
        let orig = track.original_tags.get(key);
        ui.label(rt.color(dirty_color))
            .on_hover_text(format!("{} \"{orig}\"", s.table_diff_original));
    } else {
        ui.label(rt);
    }
}
