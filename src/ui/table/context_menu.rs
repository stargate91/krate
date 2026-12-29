use eframe::egui;

use crate::core::actions::{ActionGroup, group_action_groups_by_folder};
use crate::core::discogs::DiscogsSearchMode;
use crate::core::i18n::Strings;
use crate::core::model::{FieldKey, Track};
use crate::core::online_types::OnlineProvider;
use crate::core::settings::{ColumnDef, ExternalToolDef};
use crate::core::websources::WebSourceDef;
use crate::ui::icons::{IconKind, paint_icon};
use crate::ui::{ActiveDialog, KrateApp};

pub(super) struct RowContextMenuData<'a> {
    pub column_defs: &'a [ColumnDef],
    pub external_tools: &'a [ExternalToolDef],
    pub action_groups: &'a [ActionGroup],
    pub web_sources: &'a [WebSourceDef],
    pub last_online_provider: &'a OnlineProvider,
    pub any_dirty_in_selection: bool,
    pub is_selected: bool,
}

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
    ManageCovers(u64),
    CopyTags(u64),
    CopyTagsAsText(u64),
    CutTags(u64),
    PasteTags(u64),
    SaveSelected(u64),
    RevertSelected(u64),
    OpenExport(u64),
    OpenDialog(u64, ActiveDialog),
    ImportCueTags(u64),
    OpenBatchGroups(u64),
    OpenQuickAction(u64),
    RunActionGroup(u64, ActionGroup),
    OpenTagSource(u64, OnlineProvider, Option<DiscogsSearchMode>),
    OpenCoverSearch(u64),
    RenameInline(u64),
    CopyTo(u64),
    MoveTo(u64),
    StripTags(u64),
    OptimizeFlac(u64),
    DeleteFile(u64),
}

fn ctx_menu_item(
    ui: &mut egui::Ui,
    enabled: bool,
    icon: Option<IconKind>,
    label: &str,
) -> bool {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, egui::Color32::WHITE);
    let icon_gutter = 20.0;
    let pad_x = 6.0;
    let min_w = (pad_x * 2.0 + icon_gutter + galley.size().x + 8.0)
        .max(ui.available_width())
        .max(195.0);
    let h = ui.spacing().interact_size.y;

    let clicked = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(min_w, h), egui::Sense::click());
            if ui.is_rect_visible(rect) {
                let visuals = ui.style().interact(&resp);
                if resp.hovered() && enabled {
                    ui.painter().rect_filled(
                        rect,
                        visuals.corner_radius,
                        ui.visuals().widgets.hovered.weak_bg_fill,
                    );
                }
                let fg = if enabled {
                    visuals.text_color()
                } else {
                    ui.visuals().weak_text_color()
                };
                if let Some(kind) = icon {
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(rect.min.x + pad_x + 7.0, rect.center().y),
                        egui::vec2(14.0, 14.0),
                    );
                    paint_icon(ui.painter(), icon_rect, kind, fg);
                }
                ui.painter().galley(
                    egui::pos2(
                        rect.min.x + pad_x + icon_gutter,
                        rect.center().y - galley.size().y * 0.5,
                    ),
                    galley,
                    fg,
                );
            }
            resp.clicked()
        })
        .inner;

    if clicked {
        ui.close();
    }
    clicked
}

pub(super) fn render_row_context_menu(
    ui: &mut egui::Ui,
    s: &Strings,
    track: &Track,
    data: &RowContextMenuData<'_>,
    context_action: &mut Option<RowContextAction>,
) {
    ui.set_min_width(210.0);
    let track_id = track.id;
    let can_save = if data.is_selected {
        data.any_dirty_in_selection
    } else {
        track.is_dirty()
    };

    if ctx_menu_item(ui, true, Some(IconKind::Play), "Play") {
        *context_action = Some(RowContextAction::PreviewInternal(track_id));
    }
    if ctx_menu_item(ui, true, Some(IconKind::Explorer), s.table_ctx_open_folder) {
        *context_action = Some(RowContextAction::OpenFolder(track_id));
    }

    ui.separator();

    if ctx_menu_item(ui, can_save, Some(IconKind::Save), "Save tag") {
        *context_action = Some(RowContextAction::SaveSelected(track_id));
    }
    if ctx_menu_item(ui, true, Some(IconKind::RemoveTag), "Remove tag") {
        *context_action = Some(RowContextAction::StripTags(track_id));
    }
    if ctx_menu_item(ui, true, Some(IconKind::ExtendedTags), s.table_ctx_extended) {
        *context_action = Some(RowContextAction::ExtendedTags(track_id));
    }
    if ctx_menu_item(ui, true, None, "Tag Cut") {
        *context_action = Some(RowContextAction::CutTags(track_id));
    }
    if ctx_menu_item(ui, true, None, "Tag Copy") {
        *context_action = Some(RowContextAction::CopyTags(track_id));
    }
    if ctx_menu_item(ui, true, None, "Tag Copy as Text...") {
        *context_action = Some(RowContextAction::CopyTagsAsText(track_id));
    }
    if ctx_menu_item(ui, true, None, "Tag Paste") {
        *context_action = Some(RowContextAction::PasteTags(track_id));
    }

    ui.separator();

    if ctx_menu_item(ui, true, Some(IconKind::Export), "Export...") {
        *context_action = Some(RowContextAction::OpenExport(track_id));
    }

    ui.menu_button("Convert", |ui| {
        ui.set_min_width(210.0);
        if ctx_menu_item(ui, true, Some(IconKind::TagToFile), s.menu_t2f) {
            *context_action = Some(RowContextAction::OpenDialog(
                track_id,
                ActiveDialog::TagToFilename,
            ));
        }
        if ctx_menu_item(ui, true, Some(IconKind::FileToTag), s.menu_f2t) {
            *context_action = Some(RowContextAction::OpenDialog(
                track_id,
                ActiveDialog::FilenameToTag,
            ));
        }
        if ctx_menu_item(ui, true, Some(IconKind::FileToFile), s.menu_f2f) {
            *context_action = Some(RowContextAction::OpenDialog(
                track_id,
                ActiveDialog::FilenameToFilename,
            ));
        }
        if ctx_menu_item(ui, true, Some(IconKind::TextToTag), s.menu_text_to_tag) {
            *context_action = Some(RowContextAction::OpenDialog(
                track_id,
                ActiveDialog::TextToTag,
            ));
        }
        if ctx_menu_item(ui, true, Some(IconKind::TagToTag), s.menu_t2t) {
            *context_action = Some(RowContextAction::OpenDialog(
                track_id,
                ActiveDialog::TagToTag,
            ));
        }
        if ctx_menu_item(ui, true, None, "Import Tags from CUE...") {
            *context_action = Some(RowContextAction::ImportCueTags(track_id));
        }
        ui.separator();
        if ctx_menu_item(ui, true, Some(IconKind::Hash), s.menu_numbering) {
            *context_action = Some(RowContextAction::OpenDialog(
                track_id,
                ActiveDialog::TrackNumbering,
            ));
        }
    });

    ui.menu_button("Actions", |ui| {
        ui.set_min_width(220.0);
        if ctx_menu_item(ui, true, Some(IconKind::Actions), "Actions") {
            *context_action = Some(RowContextAction::OpenBatchGroups(track_id));
        }
        if ctx_menu_item(ui, true, Some(IconKind::Bolt), "Actions (Quick)") {
            *context_action = Some(RowContextAction::OpenQuickAction(track_id));
        }
        if !data.action_groups.is_empty() {
            ui.separator();
            let grouped = group_action_groups_by_folder(data.action_groups);
            for (folder, items) in grouped.folders {
                ui.menu_button(folder, |ui| {
                    for (lbl, grp) in items {
                        if ui.button(lbl).clicked() {
                            *context_action = Some(RowContextAction::RunActionGroup(track_id, grp));
                            ui.close();
                        }
                    }
                });
            }
            for grp in grouped.root_groups {
                if ui.button(&grp.name).clicked() {
                    *context_action = Some(RowContextAction::RunActionGroup(track_id, grp));
                    ui.close();
                }
            }
        }
    });

    ui.menu_button("Tag Sources", |ui| {
        ui.set_min_width(215.0);
        if ctx_menu_item(ui, true, Some(IconKind::Globe), "MusicBrainz...") {
            *context_action = Some(RowContextAction::OpenTagSource(
                track_id,
                OnlineProvider::MusicBrainz,
                None,
            ));
        }
        ui.menu_button("Discogs", |ui| {
            for mode in DiscogsSearchMode::ALL {
                if ui.button(mode.label()).clicked() {
                    *context_action = Some(RowContextAction::OpenTagSource(
                        track_id,
                        OnlineProvider::Discogs,
                        Some(mode),
                    ));
                    ui.close();
                }
            }
        });
        if ctx_menu_item(ui, true, None, "Apple Music (Countries)...") {
            *context_action = Some(RowContextAction::OpenTagSource(
                track_id,
                OnlineProvider::AppleMusic,
                None,
            ));
        }
        if ctx_menu_item(ui, true, None, "iTunes Store (Countries)...") {
            *context_action = Some(RowContextAction::OpenTagSource(
                track_id,
                OnlineProvider::Itunes,
                None,
            ));
        }
        if ctx_menu_item(ui, true, None, "Bandcamp...") {
            *context_action = Some(RowContextAction::OpenTagSource(
                track_id,
                OnlineProvider::Bandcamp,
                None,
            ));
        }
        if ctx_menu_item(ui, true, None, "Deezer...") {
            *context_action = Some(RowContextAction::OpenTagSource(
                track_id,
                OnlineProvider::Deezer,
                None,
            ));
        }
        ui.separator();
        if ctx_menu_item(ui, true, None, "AcoustID (Fingerprint)...") {
            *context_action = Some(RowContextAction::OpenTagSource(
                track_id,
                OnlineProvider::AcoustId,
                None,
            ));
        }
        if ctx_menu_item(ui, true, None, "GnuDB / Freedb (TOC)...") {
            *context_action = Some(RowContextAction::OpenTagSource(
                track_id,
                OnlineProvider::GnuDb,
                None,
            ));
        }
        let custom_ws: Vec<_> = data
            .web_sources
            .iter()
            .filter(|w| w.name != "iTunes Store")
            .collect();
        if !custom_ws.is_empty() {
            ui.separator();
            for ws in custom_ws {
                if ui.button(&ws.name).clicked() {
                    *context_action = Some(RowContextAction::OpenTagSource(
                        track_id,
                        OnlineProvider::WebSource(ws.name.clone()),
                        None,
                    ));
                    ui.close();
                }
            }
        }
        ui.separator();
        if ctx_menu_item(ui, true, None, "Cover Art Search...") {
            *context_action = Some(RowContextAction::OpenCoverSearch(track_id));
        }
        let repeat_lbl = format!("Repeat ({})", data.last_online_provider.label());
        if ctx_menu_item(ui, true, None, &repeat_lbl) {
            *context_action = Some(RowContextAction::OpenTagSource(
                track_id,
                data.last_online_provider.clone(),
                None,
            ));
        }
    });

    ui.menu_button("Utils", |ui| {
        ui.set_min_width(210.0);
        if ctx_menu_item(ui, true, None, s.table_ctx_external) {
            *context_action = Some(RowContextAction::PlayExternal(track_id));
        }
        if ctx_menu_item(ui, can_save, Some(IconKind::Revert), "Revert Changes") {
            *context_action = Some(RowContextAction::RevertSelected(track_id));
        }
        if ctx_menu_item(ui, true, None, "Manage Covers...") {
            *context_action = Some(RowContextAction::ManageCovers(track_id));
        }
        ui.separator();
        if ctx_menu_item(ui, true, None, "Optimize FLAC (4 KB padding)") {
            *context_action = Some(RowContextAction::OptimizeFlac(track_id));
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
                    *context_action = Some(RowContextAction::EditCell(
                        track_id,
                        field.canonical_name().to_string(),
                    ));
                    ui.close();
                }
            }
            for col_def in data.column_defs.iter().filter(|c| c.visible) {
                if let Some(ef) = col_def.edit_field.as_deref()
                    && FieldKey::from_name(ef).is_none()
                    && !ef.trim().starts_with('_')
                {
                    let upper = ef.trim().to_ascii_uppercase();
                    if !upper.is_empty() && ui.button(&col_def.name).clicked() {
                        *context_action = Some(RowContextAction::EditCell(track_id, upper));
                        ui.close();
                    }
                }
            }
        });
        if ctx_menu_item(ui, true, Some(IconKind::ArrowUp), "Move Up (Alt+Up)") {
            *context_action = Some(RowContextAction::MoveUp(track_id));
        }
        if ctx_menu_item(ui, true, Some(IconKind::ArrowDown), "Move Down (Alt+Down)") {
            *context_action = Some(RowContextAction::MoveDown(track_id));
        }
        if !data.external_tools.is_empty() {
            ui.separator();
            for (t_idx, tool) in data.external_tools.iter().enumerate() {
                if ui.button(&tool.name).clicked() {
                    *context_action = Some(RowContextAction::LaunchTool(track_id, t_idx));
                    ui.close();
                }
            }
        }
    });

    ui.separator();

    if ctx_menu_item(ui, true, None, "Remove") {
        *context_action = Some(RowContextAction::RemoveFromList(track_id));
    }
    if ctx_menu_item(ui, true, Some(IconKind::Edit), "Rename") {
        *context_action = Some(RowContextAction::RenameInline(track_id));
    }
    if ctx_menu_item(ui, true, Some(IconKind::Folder), "Copy...") {
        *context_action = Some(RowContextAction::CopyTo(track_id));
    }
    if ctx_menu_item(ui, true, None, "Move...") {
        *context_action = Some(RowContextAction::MoveTo(track_id));
    }

    ui.separator();

    if ctx_menu_item(ui, true, Some(IconKind::Clear), "Delete...") {
        *context_action = Some(RowContextAction::DeleteFile(track_id));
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

pub(super) fn handle_row_context_action(app: &mut KrateApp, _s: &Strings, act: RowContextAction) {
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
        RowContextAction::RenameInline(id) => {
            select_single_row(app, id, true);
            app.start_inline_edit(id, "_FILENAME");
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
        RowContextAction::ManageCovers(id) => {
            ensure_row_in_selection(app, id, true);
            app.open_manage_covers_dialog();
        }
        RowContextAction::CopyTags(id) => {
            ensure_row_in_selection(app, id, true);
            app.copy_tags_selected();
        }
        RowContextAction::CopyTagsAsText(id) => {
            ensure_row_in_selection(app, id, false);
            app.copy_tags_as_text_selected();
        }
        RowContextAction::CutTags(id) => {
            ensure_row_in_selection(app, id, true);
            app.cut_tags_selected();
        }
        RowContextAction::PasteTags(id) => {
            ensure_row_in_selection(app, id, true);
            app.paste_tags_selected();
        }
        RowContextAction::SaveSelected(id) => {
            ensure_row_in_selection(app, id, false);
            app.save_dirty_tracks(true);
        }
        RowContextAction::RevertSelected(id) => {
            ensure_row_in_selection(app, id, true);
            app.revert_selected();
        }
        RowContextAction::OpenExport(id) => {
            ensure_row_in_selection(app, id, true);
            app.dialogs.export.tab = 1;
            app.dialogs.active = ActiveDialog::Export;
        }
        RowContextAction::OpenDialog(id, dlg) => {
            ensure_row_in_selection(app, id, true);
            app.dialogs.active = dlg;
        }
        RowContextAction::ImportCueTags(id) => {
            ensure_row_in_selection(app, id, true);
            app.import_cue_tags_dialog();
        }
        RowContextAction::OpenBatchGroups(id) => {
            ensure_row_in_selection(app, id, true);
            app.open_action_groups_dialog();
        }
        RowContextAction::OpenQuickAction(id) => {
            ensure_row_in_selection(app, id, true);
            app.open_quick_action_dialog();
        }
        RowContextAction::RunActionGroup(id, grp) => {
            ensure_row_in_selection(app, id, true);
            if let Err(e) = app.execute_action_groups(&[grp]) {
                tracing::warn!(error = %e, "Failed running action group from context menu");
                app.status_message = e;
            }
        }
        RowContextAction::OpenTagSource(id, provider, discogs_mode) => {
            ensure_row_in_selection(app, id, true);
            app.open_tag_source(provider, discogs_mode);
        }
        RowContextAction::OpenCoverSearch(id) => {
            ensure_row_in_selection(app, id, true);
            app.open_online_cover_search();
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
