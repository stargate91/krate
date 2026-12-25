use std::path::PathBuf;

use eframe::egui;

use crate::core::model::CoverKind;
use crate::ui::{ActiveDialog, KrateApp};

impl KrateApp {
    pub(super) fn handle_shortcuts_and_dnd(&mut self, ctx: &egui::Context) {
        let wants_kb = ctx.egui_wants_keyboard_input();
        let no_dialog = self.dialogs.active == ActiveDialog::None;

        let (
            ctrl_s,
            ctrl_shift_s,
            ctrl_o,
            ctrl_shift_o,
            ctrl_n,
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
            ctrl_shift_p,
            ctrl_shift_c,
            ctrl_shift_x,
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
            alt_pgdn,
            f2_key,
            f3_key,
            f5_key,
            del_key,
            ctrl_num,
            dropped,
            drop_pos,
        ) = ctx.input(|i| {
            let ctrl_s = i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::S);
            let ctrl_shift_s =
                i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::S);
            let ctrl_o = i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::O);
            let ctrl_shift_o =
                i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::O);
            let ctrl_n = i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::N);
            let ctrl_q = i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Q);
            let ctrl_f = i.modifiers.command && i.key_pressed(egui::Key::F);
            let ctrl_e = i.modifiers.command && i.key_pressed(egui::Key::E);
            let ctrl_i = i.modifiers.command && i.key_pressed(egui::Key::I);
            let ctrl_k = i.modifiers.command && i.key_pressed(egui::Key::K);
            let ctrl_shift_p =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::P);
            let ctrl_shift_c =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::C);
            let ctrl_shift_x =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::X);
            let ctrl_shift_v =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::V);
            let ctrl_a =
                !wants_kb && i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::A);
            let ctrl_shift_a =
                !wants_kb && i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::A);
            let ctrl_u =
                !wants_kb && i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::U);
            let ctrl_z =
                !wants_kb && i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z);
            let ctrl_y = !wants_kb
                && i.modifiers.command
                && (i.key_pressed(egui::Key::Y)
                    || (i.modifiers.shift && i.key_pressed(egui::Key::Z)));
            let alt_1 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num1);
            let alt_2 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num2);
            let alt_3 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num3);
            let alt_4 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num4);
            let alt_5 = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::Num5);
            let alt_6 = !wants_kb
                && i.modifiers.alt
                && !i.modifiers.shift
                && i.key_pressed(egui::Key::Num6);
            let alt_shift_6 = !wants_kb
                && i.modifiers.alt
                && i.modifiers.shift
                && i.key_pressed(egui::Key::Num6);
            let alt_t = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::T);
            let alt_up = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::ArrowUp);
            let alt_down = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::ArrowDown);
            let alt_pgdn = !wants_kb && i.modifiers.alt && i.key_pressed(egui::Key::PageDown);
            let f2_key = !wants_kb && i.key_pressed(egui::Key::F2);
            let f3_key = no_dialog && self.inline_edit.is_none() && i.key_pressed(egui::Key::F3);
            let f5_key = i.key_pressed(egui::Key::F5);
            let del_key =
                !wants_kb && no_dialog && self.inline_edit.is_none() && i.key_pressed(egui::Key::Delete);
            let ctrl_num = if !wants_kb && i.modifiers.command && !i.modifiers.shift && !i.modifiers.alt {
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
                ctrl_o,
                ctrl_shift_o,
                ctrl_n,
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
                ctrl_shift_p,
                ctrl_shift_c,
                ctrl_shift_x,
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
                alt_pgdn,
                f2_key,
                f3_key,
                f5_key,
                del_key,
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
        if ctrl_o || ctrl_n {
            self.open_folder_dialog(false);
        }
        if ctrl_q {
            self.settings.show_tag_panel = !self.settings.show_tag_panel;
        }
        if ctrl_shift_o {
            self.dialogs.active = ActiveDialog::Options;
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
            self.view_dirty = true;
        }
        if ctrl_e {
            self.dialogs.active = ActiveDialog::Export;
        }
        if ctrl_i {
            self.open_musicbrainz_dialog();
        }
        if ctrl_k {
            self.dialogs.active = ActiveDialog::TrackNumbering;
        }
        if ctrl_shift_p {
            self.batch_generate_playlists_selected();
        }
        if let Some(tool_idx) = ctrl_num {
            self.launch_external_tool(tool_idx);
        }
        if ctrl_shift_c {
            self.copy_tags_selected();
        }
        if ctrl_shift_x {
            self.cut_tags_selected();
        }
        if ctrl_shift_v {
            self.paste_tags_selected();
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
            self.dialogs.batch.error = None;
            self.dialogs.batch.tab = crate::ui::dialogs::BatchTab::Groups;
            self.dialogs.active = ActiveDialog::BatchActions;
        }
        if alt_shift_6 {
            self.dialogs.batch.error = None;
            if self.dialogs.batch.tab == crate::ui::dialogs::BatchTab::Groups {
                self.dialogs.batch.tab = crate::ui::dialogs::BatchTab::Case;
            }
            self.dialogs.active = ActiveDialog::QuickAction;
        }
        if alt_t {
            self.open_extended_tags_dialog();
        }
        if alt_up {
            self.move_selected_rows(-1);
        }
        if alt_down {
            self.move_selected_rows(1);
        }
        if alt_pgdn {
            self.move_selected_to_bottom();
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
        if del_key {
            self.remove_selected_from_list();
        }
        if f2_key
            && self.inline_edit.is_none()
            && let Some(first) = self.selected_tracks_in_display_order().first()
        {
            let id = first.id;
            let field = self.last_clicked_edit_field.clone();
            self.start_inline_edit(id, &field);
        }
        if ctrl_a {
            self.selected_ids.clear();
            for &idx in &self.visible_indices {
                self.selected_ids.insert(self.tracks[idx].id);
            }
            self.editor_sync_needed = true;
        }
        if ctrl_shift_a {
            self.invert_selection();
        }
        if ctrl_u {
            self.unselect_all();
        }
        if !dropped.is_empty() {
            let over_cover = match (self.cover_drop_rect, drop_pos) {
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
            if over_cover && is_single_image && !self.selected_ids.is_empty() {
                let append = ctx.input(|i| i.modifiers.shift);
                self.apply_cover_from_image_path(&dropped[0], CoverKind::Front, append);
            } else {
                let append = ctx.input(|i| i.modifiers.shift);
                self.scan_paths(dropped, append);
            }
        }
    }

    pub(super) fn handle_close_guard(&mut self, ctx: &egui::Context) {
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && !self.allow_close && self.dirty_count() > 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialogs.active = ActiveDialog::ConfirmClose;
        }
    }
}
