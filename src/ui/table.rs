use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::i18n::Strings;
use crate::core::model::{FieldKey, Track};
use crate::core::settings::ColumnId;
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, draw_inline_icon, icon_button, small_icon_button};

fn column_to_editable_field(col: ColumnId) -> Option<FieldKey> {
    match col {
        ColumnId::Title => Some(FieldKey::Title),
        ColumnId::Artist => Some(FieldKey::Artist),
        ColumnId::Album => Some(FieldKey::Album),
        ColumnId::AlbumArtist => Some(FieldKey::AlbumArtist),
        ColumnId::Composer => Some(FieldKey::Composer),
        ColumnId::Year => Some(FieldKey::Year),
        ColumnId::Track => Some(FieldKey::Track),
        ColumnId::Genre => Some(FieldKey::Genre),
        _ => None,
    }
}

pub fn show_table_panel(app: &mut KrateApp, ui: &mut egui::Ui) {
    let s = app.strings();
    let mut inline_commit = false;
    let mut inline_cancel = false;

    egui::CentralPanel::default().show(ui, |ui| {
        ui.horizontal(|ui| {
            draw_inline_icon(ui, IconKind::Search, 14.0, ui.visuals().weak_text_color());
            ui.label(s.table_filter_label);
            let edit = egui::TextEdit::singleline(&mut app.filter_query)
                .desired_width(280.0)
                .hint_text(s.table_filter_hint);
            let resp = ui.add(edit);
            if app.filter_focus_requested {
                resp.request_focus();
                app.filter_focus_requested = false;
            }
            if resp.changed() {
                app.view_dirty = true;
            }
            resp.on_hover_text(s.table_filter_tooltip);

            if !app.filter_query.is_empty()
                && small_icon_button(ui, IconKind::Clear, true)
                    .on_hover_text(s.table_clear_filter)
                    .clicked()
            {
                app.filter_query.clear();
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
                        "{} {}",
                        app.visible_indices.len(),
                        s.table_matches_word
                    ))
                    .small()
                    .color(ui.visuals().weak_text_color()),
                );
            });
        });

        ui.separator();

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

        let visible_cols: Vec<(ColumnId, f32)> = app
            .settings
            .columns
            .iter()
            .filter(|c| c.visible)
            .map(|c| (c.id, c.width))
            .collect();

        if visible_cols.is_empty() {
            ui.label(s.table_all_cols_hidden);
            return;
        }

        let row_count = app.visible_indices.len();
        let mut clicked_row: Option<(usize, u64, bool, bool, Option<FieldKey>)> = None;
        let mut double_clicked_id: Option<u64> = None;
        let mut context_action: Option<RowContextAction> = None;
        let mut new_sort_col: Option<ColumnId> = None;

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
            app.scroll_to_vis_idx = Some(next);
            app.cover_texture = None;
            app.editor_sync_needed = true;
        }

        let mut table = TableBuilder::new(ui)
            .id_salt("tracks_table")
            .striped(true)
            .resizable(true)
            .sense(egui::Sense::click())
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center));

        if let Some(scroll_row) = app.scroll_to_vis_idx.take() {
            table = table.scroll_to_row(scroll_row, None);
        }

        for (idx, (col_id, width)) in visible_cols.iter().enumerate() {
            let is_last = idx + 1 == visible_cols.len();
            let col = if *col_id == ColumnId::Dirty {
                Column::exact(*width).clip(true)
            } else if is_last {
                Column::remainder().at_least(60.0).clip(true)
            } else {
                Column::initial(*width).at_least(40.0).clip(true)
            };
            table = table.column(col);
        }

        let dirty_color = egui::Color32::from_rgb(235, 165, 50);
        let error_color = egui::Color32::from_rgb(225, 80, 80);

        let mut inline_edit = app.inline_edit.take();

        table
            .header(24.0, |mut header| {
                for (col_id, _) in &visible_cols {
                    header.col(|ui| {
                        let arrow = if app.sort_spec.column == *col_id {
                            if app.sort_spec.ascending { " [v]" } else { " [^]" }
                        } else {
                            ""
                        };
                        let label = format!("{}{}", s.column_label(*col_id), arrow);
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new(label).strong())
                                    .frame(false),
                            )
                            .clicked()
                        {
                            new_sort_col = Some(*col_id);
                        }
                    });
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

                    let mut clicked_col_field: Option<FieldKey> = None;

                    for (col_id, _) in &visible_cols {
                        let col_resp = row.col(|ui| {
                            if let Some(edit) = inline_edit.as_mut()
                                && edit.track_id == track_id
                                && column_to_editable_field(*col_id) == Some(edit.field)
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
                                render_cell(ui, s, track, *col_id, dirty_color, error_color);
                            }
                        });
                        if col_resp.1.hovered()
                            && let Some(fk) = column_to_editable_field(*col_id)
                        {
                            clicked_col_field = Some(fk);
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
                        ui.separator();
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
                                    context_action =
                                        Some(RowContextAction::EditCell(track_id, field));
                                    ui.close();
                                }
                            }
                        });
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
                    });
                });
            });

        app.inline_edit = inline_edit;

        if inline_commit {
            app.commit_inline_edit();
        } else if inline_cancel {
            app.inline_edit = None;
        }

        if let Some(col_id) = new_sort_col {
            if app.sort_spec.column == col_id {
                app.sort_spec.ascending = !app.sort_spec.ascending;
            } else {
                app.sort_spec.column = col_id;
                app.sort_spec.ascending = true;
            }
            app.view_dirty = true;
            app.sort_needed = true;
        }

        if let Some((vis_idx, track_id, ctrl, shift, col_field)) = clicked_row {
            if let Some(fk) = col_field {
                app.last_clicked_editable_field = fk;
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
                RowContextAction::EditCell(id, field) => {
                    app.selected_ids.clear();
                    app.selected_ids.insert(id);
                    app.last_clicked_editable_field = field;
                    app.editor_sync_needed = true;
                    app.start_inline_edit(id, field);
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
            }
        }
    });
}

enum RowContextAction {
    PreviewInternal(u64),
    PlayExternal(u64),
    OpenFolder(u64),
    EditCell(u64, FieldKey),
    SaveOne(u64),
    RevertOne(u64),
}

fn handle_row_selection(
    app: &mut KrateApp,
    vis_idx: usize,
    track_id: u64,
    ctrl: bool,
    shift: bool,
) {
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
    app.cover_texture = None;
    app.editor_sync_needed = true;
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
