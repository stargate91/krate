use eframe::egui;

use crate::core::actions::ActionGroup;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::i18n::Strings;
use crate::core::model::{FieldKey, Track};
use crate::core::online_types::OnlineProvider;
use crate::core::settings::{ColumnDef, ExternalToolDef};
use crate::core::websources::WebSourceDef;
use crate::ui::ActiveDialog;
use crate::ui::icons::IconKind;
use crate::ui::menus_shared::{
    SharedConvertAction, SharedTagSourceAction, menu_item_row, render_action_groups_menu_items,
    render_convert_menu_items, render_tag_sources_menu_items,
};

pub(super) struct RowContextMenuData<'a> {
    pub column_defs: &'a [ColumnDef],
    pub external_tools: &'a [ExternalToolDef],
    pub action_groups: &'a [ActionGroup],
    pub web_sources: &'a [WebSourceDef],
    pub last_online_provider: &'a OnlineProvider,
    pub any_dirty_in_selection: bool,
    pub is_selected: bool,
}

pub(crate) enum RowContextAction {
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
    menu_item_row(ui, enabled, icon, true, label, "", 195.0)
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
        if let Some(conv) = render_convert_menu_items(ui, s, true, true, false) {
            *context_action = Some(match conv {
                SharedConvertAction::OpenDialog(dlg) => RowContextAction::OpenDialog(track_id, dlg),
                SharedConvertAction::ImportCueTags => RowContextAction::ImportCueTags(track_id),
            });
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
            if let Some(grp) = render_action_groups_menu_items(ui, data.action_groups, true) {
                *context_action = Some(RowContextAction::RunActionGroup(track_id, grp));
            }
        }
    });

    ui.menu_button("Tag Sources", |ui| {
        ui.set_min_width(215.0);
        if let Some(ts) = render_tag_sources_menu_items(
            ui,
            data.web_sources,
            data.last_online_provider,
            true,
            true,
            true,
            "",
        ) {
            *context_action = Some(match ts {
                SharedTagSourceAction::OpenProvider(p, mode) => {
                    RowContextAction::OpenTagSource(track_id, p, mode)
                }
                SharedTagSourceAction::OpenCoverSearch => RowContextAction::OpenCoverSearch(track_id),
                SharedTagSourceAction::RepeatLast => {
                    RowContextAction::OpenTagSource(track_id, data.last_online_provider.clone(), None)
                }
            });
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
