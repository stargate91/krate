use crate::ui::table::RowContextAction;
use crate::ui::{ActiveDialog, KrateApp};

fn select_single_row(app: &mut KrateApp, id: u64, sync_editor: bool) {
    app.ws.selected_ids.clear();
    app.ws.selected_ids.insert(id);
    if sync_editor {
        app.editor.sync_needed = true;
    }
}

fn ensure_row_in_selection(app: &mut KrateApp, id: u64, sync_editor: bool) {
    if !app.ws.selected_ids.contains(&id) {
        select_single_row(app, id, sync_editor);
    }
}

impl KrateApp {
    pub(crate) fn handle_row_context_action(&mut self, act: RowContextAction) {
        match act {
            RowContextAction::PreviewInternal(id) => {
                select_single_row(self, id, true);
                self.preview_selected_internally();
            }
            RowContextAction::PlayExternal(id) => {
                select_single_row(self, id, true);
                self.open_selected_in_player();
            }
            RowContextAction::OpenFolder(id) => {
                if let Some(tr) = self.ws.track_by_id(id)
                    && let Some(parent) = tr.path.parent()
                    && let Err(e) = open::that(parent)
                {
                    tracing::warn!(dir = %parent.display(), error = %e, "Failed opening track parent folder");
                    self.status_message = format!("Failed to open folder: {e}");
                }
            }
            RowContextAction::LaunchTool(id, tool_idx) => {
                ensure_row_in_selection(self, id, false);
                self.launch_external_tool(tool_idx);
            }
            RowContextAction::EditCell(id, field_name) => {
                select_single_row(self, id, true);
                self.table.last_clicked_edit_field = field_name.clone();
                self.start_inline_edit(id, &field_name);
            }
            RowContextAction::RenameInline(id) => {
                select_single_row(self, id, true);
                self.start_inline_edit(id, "_FILENAME");
            }
            RowContextAction::MoveUp(id) => {
                ensure_row_in_selection(self, id, true);
                self.ws.move_selected_rows(-1);
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
            RowContextAction::MoveDown(id) => {
                ensure_row_in_selection(self, id, true);
                self.ws.move_selected_rows(1);
                self.ui_rev = self.ui_rev.wrapping_add(1);
            }
            RowContextAction::RemoveFromList(id) => {
                ensure_row_in_selection(self, id, false);
                self.remove_selected_from_list();
            }
            RowContextAction::ExtendedTags(id) => {
                ensure_row_in_selection(self, id, true);
                self.open_extended_tags_dialog();
            }
            RowContextAction::ManageCovers(id) => {
                ensure_row_in_selection(self, id, true);
                self.open_manage_covers_dialog();
            }
            RowContextAction::CopyTags(id) => {
                ensure_row_in_selection(self, id, true);
                self.copy_tags_selected();
            }
            RowContextAction::CopyTagsAsText(id) => {
                ensure_row_in_selection(self, id, false);
                self.copy_tags_as_text_selected();
            }
            RowContextAction::CutTags(id) => {
                ensure_row_in_selection(self, id, true);
                self.cut_tags_selected();
            }
            RowContextAction::PasteTags(id) => {
                ensure_row_in_selection(self, id, true);
                self.paste_tags_selected();
            }
            RowContextAction::SaveSelected(id) => {
                ensure_row_in_selection(self, id, false);
                self.save_dirty_tracks(true);
            }
            RowContextAction::RevertSelected(id) => {
                ensure_row_in_selection(self, id, true);
                self.revert_selected();
            }
            RowContextAction::OpenExport(id) => {
                ensure_row_in_selection(self, id, true);
                self.dialogs.export.tab = 1;
                self.dialogs.active = ActiveDialog::Export;
            }
            RowContextAction::OpenDialog(id, dlg) => {
                ensure_row_in_selection(self, id, true);
                self.dialogs.active = dlg;
            }
            RowContextAction::ImportCueTags(id) => {
                ensure_row_in_selection(self, id, true);
                self.import_cue_tags_dialog();
            }
            RowContextAction::OpenBatchGroups(id) => {
                ensure_row_in_selection(self, id, true);
                self.open_action_groups_dialog();
            }
            RowContextAction::OpenQuickAction(id) => {
                ensure_row_in_selection(self, id, true);
                self.open_quick_action_dialog();
            }
            RowContextAction::RunActionGroup(id, grp) => {
                ensure_row_in_selection(self, id, true);
                if let Err(e) = self.execute_action_groups(&[grp]) {
                    tracing::warn!(error = %e, "Failed running action group from context menu");
                    self.status_message = e;
                }
            }
            RowContextAction::OpenTagSource(id, provider, discogs_mode) => {
                ensure_row_in_selection(self, id, true);
                self.open_tag_source(provider, discogs_mode);
            }
            RowContextAction::OpenCoverSearch(id) => {
                ensure_row_in_selection(self, id, true);
                self.open_online_cover_search();
            }
            RowContextAction::CopyTo(id) => {
                ensure_row_in_selection(self, id, true);
                self.copy_or_move_selected(true);
            }
            RowContextAction::MoveTo(id) => {
                ensure_row_in_selection(self, id, true);
                self.copy_or_move_selected(false);
            }
            RowContextAction::StripTags(id) => {
                ensure_row_in_selection(self, id, true);
                self.strip_all_tags_selected();
            }
            RowContextAction::OptimizeFlac(id) => {
                ensure_row_in_selection(self, id, true);
                self.optimize_flac_selected();
            }
            RowContextAction::DeleteFile(id) => {
                ensure_row_in_selection(self, id, true);
                self.request_delete_selected();
            }
        }
    }
}

