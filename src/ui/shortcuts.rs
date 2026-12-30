use std::path::PathBuf;

use eframe::egui;

use crate::core::model::CoverKind;
use crate::ui::{ActiveDialog, KrateApp};

impl KrateApp {
    pub(super) fn handle_shortcuts_and_dnd(&mut self, ctx: &egui::Context) {
        let wants_kb = ctx.egui_wants_keyboard_input();
        let no_dialog = self.dialogs.active == ActiveDialog::None;
        let list_focused = !wants_kb && no_dialog && self.table.inline_edit.is_none();

        let (
            ctrl_s,
            ctrl_shift_s,
            ctrl_r,
            ctrl_t,
            ctrl_shift_t,
            ctrl_d,
            ctrl_h,
            ctrl_o,
            ctrl_m,
            ctrl_alt_a,
            ctrl_alt_m,
            ctrl_q,
            ctrl_f,
            ctrl_a,
            ctrl_shift_a,
            ctrl_u,
            ctrl_z,
            ctrl_y,
            ctrl_e,
            ctrl_i,
            ctrl_k,
            ctrl_p,
            ctrl_shift_p,
            ctrl_c,
            ctrl_x,
            ctrl_v,
            ctrl_shift_c,
            ctrl_shift_v,
            alt_1,
            alt_2,
            alt_3,
            alt_4,
            alt_5,
            alt_6,
            alt_shift_6,
            alt_t,
            alt_up,
            alt_down,
            alt_pgup,
            alt_pgdn,
            f2_key,
            f3_key,
            f5_key,
            del_key,
            ctrl_del_key,
            ctrl_num,
            dropped,
            drop_pos,
        ) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;

            let ctrl_s = cmd && !shift && !alt && i.key_pressed(egui::Key::S);
            let ctrl_shift_s = cmd && shift && !alt && i.key_pressed(egui::Key::S);
            let ctrl_r = list_focused && cmd && !shift && !alt && i.key_pressed(egui::Key::R);
            let ctrl_t = list_focused && cmd && !shift && !alt && i.key_pressed(egui::Key::T);
            let ctrl_shift_t =
                list_focused && cmd && shift && !alt && i.key_pressed(egui::Key::T);
            let ctrl_d = !wants_kb && cmd && !shift && !alt && i.key_pressed(egui::Key::D);
            let ctrl_h = !wants_kb && cmd && !shift && !alt && i.key_pressed(egui::Key::H);
            let ctrl_o = !wants_kb && cmd && !shift && !alt && i.key_pressed(egui::Key::O);
            let ctrl_m = !wants_kb && cmd && !shift && !alt && i.key_pressed(egui::Key::M);
            let ctrl_alt_a = !wants_kb && cmd && alt && !shift && i.key_pressed(egui::Key::A);
            let ctrl_alt_m = !wants_kb && cmd && alt && !shift && i.key_pressed(egui::Key::M);
            let ctrl_q = cmd && !shift && !alt && i.key_pressed(egui::Key::Q);
            let ctrl_f = cmd && !shift && !alt && i.key_pressed(egui::Key::F);
            let ctrl_e = !wants_kb && cmd && !shift && !alt && i.key_pressed(egui::Key::E);
            let ctrl_i = !wants_kb && cmd && !shift && !alt && i.key_pressed(egui::Key::I);
            let ctrl_k = !wants_kb && cmd && !shift && !alt && i.key_pressed(egui::Key::K);
            let ctrl_p = !wants_kb && cmd && !shift && !alt && i.key_pressed(egui::Key::P);
            let ctrl_shift_p = !wants_kb && cmd && shift && !alt && i.key_pressed(egui::Key::P);
            let ctrl_c = list_focused && cmd && !shift && !alt && i.key_pressed(egui::Key::C);
            let ctrl_x = list_focused && cmd && !shift && !alt && i.key_pressed(egui::Key::X);
            let ctrl_v = list_focused && cmd && !shift && !alt && i.key_pressed(egui::Key::V);
            let ctrl_shift_c = list_focused && cmd && shift && !alt && i.key_pressed(egui::Key::C);
            let ctrl_shift_v = list_focused && cmd && shift && !alt && i.key_pressed(egui::Key::V);
            let ctrl_a = list_focused && cmd && !shift && !alt && i.key_pressed(egui::Key::A);
            let ctrl_shift_a = list_focused && cmd && shift && !alt && i.key_pressed(egui::Key::A);
            let ctrl_u = list_focused && cmd && !shift && !alt && i.key_pressed(egui::Key::U);
            let ctrl_z = list_focused && cmd && !shift && !alt && i.key_pressed(egui::Key::Z);
            let ctrl_y = list_focused
                && cmd
                && !alt
                && (i.key_pressed(egui::Key::Y) || (shift && i.key_pressed(egui::Key::Z)));
            let alt_1 = !wants_kb && alt && i.key_pressed(egui::Key::Num1);
            let alt_2 = !wants_kb && alt && i.key_pressed(egui::Key::Num2);
            let alt_3 = !wants_kb && alt && i.key_pressed(egui::Key::Num3);
            let alt_4 = !wants_kb && alt && i.key_pressed(egui::Key::Num4);
            let alt_5 = !wants_kb && alt && i.key_pressed(egui::Key::Num5);
            let alt_6 = !wants_kb && alt && !shift && i.key_pressed(egui::Key::Num6);
            let alt_shift_6 = !wants_kb && alt && shift && i.key_pressed(egui::Key::Num6);
            let alt_t = !wants_kb && alt && !cmd && i.key_pressed(egui::Key::T);
            let alt_up = !wants_kb && alt && i.key_pressed(egui::Key::ArrowUp);
            let alt_down = !wants_kb && alt && i.key_pressed(egui::Key::ArrowDown);
            let alt_pgup = !wants_kb && alt && i.key_pressed(egui::Key::PageUp);
            let alt_pgdn = !wants_kb && alt && i.key_pressed(egui::Key::PageDown);
            let f2_key = list_focused && i.key_pressed(egui::Key::F2);
            let f3_key = no_dialog && self.table.inline_edit.is_none() && i.key_pressed(egui::Key::F3);
            let f5_key = i.key_pressed(egui::Key::F5);
            let del_key = list_focused && !cmd && i.key_pressed(egui::Key::Delete);
            let ctrl_del_key = list_focused && cmd && i.key_pressed(egui::Key::Delete);
            let ctrl_num = if !wants_kb && cmd && !shift && !alt {
                if i.key_pressed(egui::Key::Num1) { Some(0usize) }
                else if i.key_pressed(egui::Key::Num2) { Some(1) }
                else if i.key_pressed(egui::Key::Num3) { Some(2) }
                else if i.key_pressed(egui::Key::Num4) { Some(3) }
                else if i.key_pressed(egui::Key::Num5) { Some(4) }
                else if i.key_pressed(egui::Key::Num6) { Some(5) }
                else if i.key_pressed(egui::Key::Num7) { Some(6) }
                else if i.key_pressed(egui::Key::Num8) { Some(7) }
                else if i.key_pressed(egui::Key::Num9) { Some(8) }
                else if i.key_pressed(egui::Key::Num0) { Some(9) }
                else { None }
            } else {
                None
            };
            let dropped: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect();
            let drop_pos = i.pointer.latest_pos();
            (
                ctrl_s,
                ctrl_shift_s,
                ctrl_r,
                ctrl_t,
                ctrl_shift_t,
                ctrl_d,
                ctrl_h,
                ctrl_o,
                ctrl_m,
                ctrl_alt_a,
                ctrl_alt_m,
                ctrl_q,
                ctrl_f,
                ctrl_a,
                ctrl_shift_a,
                ctrl_u,
                ctrl_z,
                ctrl_y,
                ctrl_e,
                ctrl_i,
                ctrl_k,
                ctrl_p,
                ctrl_shift_p,
                ctrl_c,
                ctrl_x,
                ctrl_v,
                ctrl_shift_c,
                ctrl_shift_v,
                alt_1,
                alt_2,
                alt_3,
                alt_4,
                alt_5,
                alt_6,
                alt_shift_6,
                alt_t,
                alt_up,
                alt_down,
                alt_pgup,
                alt_pgdn,
                f2_key,
                f3_key,
                f5_key,
                del_key,
                ctrl_del_key,
                ctrl_num,
                dropped,
                drop_pos,
            )
        });

        if ctrl_s {
            self.save_dirty_tracks(false);
        }
        if ctrl_shift_s {
            self.force_rewrite_selected_tracks();
        }
        if ctrl_r {
            self.strip_all_tags_selected();
        }
        if ctrl_t {
            self.read_selected_tags();
        }
        if ctrl_shift_t {
            self.preview_selected_internally();
        }
        if ctrl_d {
            self.open_folder_dialog(false);
        }
        if ctrl_h {
            self.open_folder_dialog(true);
        }
        if ctrl_o {
            self.dialogs.active = ActiveDialog::Options;
        }
        if ctrl_m {
            self.open_favorite_directory();
        }
        if ctrl_alt_a {
            self.replace_selected_cover_from_dialog(true);
        }
        if ctrl_alt_m {
            self.open_manage_covers_dialog();
        }
        if ctrl_q {
            self.settings.show_tag_panel = !self.settings.show_tag_panel;
        }
        if ctrl_f {
            self.settings.show_filter_bar = true;
            self.filter_focus_requested = true;
        }
        if f3_key {
            self.settings.show_filter_bar = !self.settings.show_filter_bar;
            if self.settings.show_filter_bar {
                self.filter_focus_requested = true;
            }
            self.ws.view_dirty = true;
        }
        if ctrl_e {
            self.dialogs.export.tab = 1;
            self.dialogs.active = ActiveDialog::Export;
        }
        if ctrl_i {
            self.open_musicbrainz_dialog();
        }
        if ctrl_k {
            self.dialogs.active = ActiveDialog::TrackNumbering;
        }
        if ctrl_p {
            self.save_playlist_quick(false);
        }
        if ctrl_shift_p {
            self.batch_generate_playlists_selected();
        }
        if let Some(tool_idx) = ctrl_num {
            self.launch_external_tool(tool_idx);
        }
        if ctrl_c {
            self.copy_tags_selected();
        }
        if ctrl_x {
            self.cut_tags_selected();
        }
        if ctrl_v {
            self.paste_tags_selected();
        }
        if ctrl_shift_c {
            self.copy_or_move_selected(true);
        }
        if ctrl_shift_v {
            self.copy_or_move_selected(false);
        }
        if alt_1 {
            self.dialogs.active = ActiveDialog::TagToFilename;
        }
        if alt_2 {
            self.dialogs.active = ActiveDialog::FilenameToTag;
        }
        if alt_3 {
            self.dialogs.active = ActiveDialog::FilenameToFilename;
        }
        if alt_4 {
            self.dialogs.active = ActiveDialog::TextToTag;
        }
        if alt_5 {
            self.dialogs.active = ActiveDialog::TagToTag;
        }
        if alt_6 {
            self.open_action_groups_dialog();
        }
        if alt_shift_6 {
            self.open_quick_action_dialog();
        }
        if alt_t {
            self.open_extended_tags_dialog();
        }
        if alt_up {
            self.ws.move_selected_rows(-1);
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if alt_down {
            self.ws.move_selected_rows(1);
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if alt_pgup {
            self.ws.move_selected_to_top();
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if alt_pgdn {
            self.ws.move_selected_to_bottom();
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        if f5_key {
            self.refresh_workspace();
        }
        if ctrl_z {
            self.undo();
        }
        if ctrl_y {
            self.redo();
        }
        if ctrl_del_key {
            self.request_delete_selected();
        } else if del_key {
            self.remove_selected_from_list();
        }
        if f2_key
            && let Some(first) = self.ws.selected_tracks_in_display_order().first()
        {
            let id = first.id;
            let field = self.table.last_clicked_edit_field.clone();
            self.start_inline_edit(id, &field);
        }
        if ctrl_a {
            self.ws.select_all_visible();
            self.invalidate_selection_caches();
        }
        if ctrl_shift_a {
            self.ws.invert_selection();
            self.invalidate_selection_caches();
        }
        if ctrl_u {
            self.ws.unselect_all();
            self.invalidate_selection_caches();
        }
        if !dropped.is_empty() {
            let over_cover = match (self.covers.drop_rect, drop_pos) {
                (Some(r), Some(pos)) => r.contains(pos),
                _ => false,
            };
            let is_single_image = dropped.len() == 1
                && dropped[0]
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| {
                        matches!(
                            e.to_ascii_lowercase().as_str(),
                            "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif"
                        )
                    });
            if over_cover && is_single_image {
                if self.ws.selected_ids.is_empty() {
                    self.status_message = "Select at least one track before dropping a cover image.".to_string();
                } else {
                    let append = ctx.input(|i| i.modifiers.shift);
                    self.apply_cover_from_image_path(&dropped[0], CoverKind::Front, append);
                }
            } else {
                let append = ctx.input(|i| i.modifiers.shift);
                self.scan_paths(dropped, append);
            }
        }
    }

    pub(super) fn handle_close_guard(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && !self.allow_close && self.ws.dirty_count() > 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialogs.active = ActiveDialog::ConfirmClose;
        }
    }
}
