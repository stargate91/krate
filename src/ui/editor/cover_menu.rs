use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::CoverKind;
use crate::ui::dialogs::BatchTab;
use crate::ui::{ActiveDialog, KrateApp};

pub(super) enum CoverCtxAction {
    Add,
    Replace,
    Extract,
    Adjust,
    Cut,
    Copy,
    Paste,
    Remove,
    Revert,
    Manage,
    SetKind(usize, CoverKind),
    EditDescription(usize, String),
    ToggleAspectRatio,
}

pub(super) struct CoverMenuState {
    pub has_selection: bool,
    pub has_cover_any: bool,
    pub has_single_art: bool,
    pub is_mixed: bool,
    pub cover_dirty: bool,
    pub keep_aspect: bool,
    pub active_cover_idx: usize,
    pub active_kind: Option<CoverKind>,
    pub active_desc: String,
}

pub(super) fn render_cover_context_menu(
    ui: &mut egui::Ui,
    s: &Strings,
    st: &CoverMenuState,
    ctx_action: &mut Option<CoverCtxAction>,
) {
    ui.set_min_width(210.0);
    if ui
        .add_enabled(
            st.has_selection,
            egui::Button::new("Add cover...\tCtrl+Alt+A"),
        )
        .clicked()
    {
        *ctx_action = Some(CoverCtxAction::Add);
        ui.close();
    }
    if ui
        .add_enabled(st.has_cover_any, egui::Button::new("Remove cover"))
        .clicked()
    {
        *ctx_action = Some(CoverCtxAction::Remove);
        ui.close();
    }
    if ui
        .add_enabled(st.has_cover_any, egui::Button::new("Replace cover..."))
        .clicked()
    {
        *ctx_action = Some(CoverCtxAction::Replace);
        ui.close();
    }
    if ui
        .add_enabled(st.has_single_art, egui::Button::new("Extract cover..."))
        .clicked()
    {
        *ctx_action = Some(CoverCtxAction::Extract);
        ui.close();
    }
    if ui
        .add_enabled(st.has_cover_any, egui::Button::new("Adjust cover..."))
        .clicked()
    {
        *ctx_action = Some(CoverCtxAction::Adjust);
        ui.close();
    }
    ui.separator();
    if ui
        .add_enabled(
            st.has_selection,
            egui::Button::new("Manage covers...\tCtrl+Alt+M"),
        )
        .clicked()
    {
        *ctx_action = Some(CoverCtxAction::Manage);
        ui.close();
    }
    ui.separator();
    ui.add_enabled_ui(st.has_cover_any, |ui| {
        ui.menu_button("Set cover type", |ui| {
            for kind in CoverKind::ALL {
                if ui
                    .radio(st.active_kind == Some(kind), kind.label())
                    .clicked()
                {
                    *ctx_action = Some(CoverCtxAction::SetKind(st.active_cover_idx, kind));
                    ui.close();
                }
            }
        });
        if ui.button("Set cover description...").clicked() {
            *ctx_action = Some(CoverCtxAction::EditDescription(
                st.active_cover_idx,
                st.active_desc.clone(),
            ));
            ui.close();
        }
    });
    ui.separator();
    if ui
        .add_enabled(st.has_single_art, egui::Button::new("Cut cover"))
        .clicked()
    {
        *ctx_action = Some(CoverCtxAction::Cut);
        ui.close();
    }
    if ui
        .add_enabled(st.has_single_art, egui::Button::new("Copy cover"))
        .clicked()
    {
        *ctx_action = Some(CoverCtxAction::Copy);
        ui.close();
    }
    if ui
        .add_enabled(st.has_selection, egui::Button::new("Paste cover"))
        .clicked()
    {
        *ctx_action = Some(CoverCtxAction::Paste);
        ui.close();
    }
    ui.separator();
    let mut aspect_chk = st.keep_aspect;
    if ui.checkbox(&mut aspect_chk, "Correct aspect ratio").changed() {
        *ctx_action = Some(CoverCtxAction::ToggleAspectRatio);
        ui.close();
    }
    if st.cover_dirty {
        ui.separator();
        if ui.button(s.editor_cover_revert).clicked() {
            *ctx_action = Some(CoverCtxAction::Revert);
            ui.close();
        }
    }
}

pub(super) fn dispatch_cover_ctx_action(
    app: &mut KrateApp,
    act: CoverCtxAction,
    st: &CoverMenuState,
) {
    match act {
        CoverCtxAction::Add => app.replace_selected_cover_from_dialog(true),
        CoverCtxAction::Replace => {
            if st.is_mixed {
                app.replace_selected_cover_from_dialog(false);
            } else {
                app.replace_active_cover_slot_from_dialog(st.active_cover_idx);
            }
        }
        CoverCtxAction::Extract => app.export_selected_cover(),
        CoverCtxAction::Adjust => {
            app.dialogs.batch.tab = BatchTab::CoverActions;
            app.dialogs.active = ActiveDialog::QuickAction;
        }
        CoverCtxAction::Cut => app.cut_selected_cover(),
        CoverCtxAction::Copy => app.copy_selected_cover(),
        CoverCtxAction::Paste => app.paste_cover_to_selected(false),
        CoverCtxAction::Remove => {
            if st.is_mixed {
                app.remove_all_covers_from_selected();
            } else {
                app.remove_current_cover_from_selected();
            }
        }
        CoverCtxAction::Revert => app.revert_selected_covers(),
        CoverCtxAction::Manage => app.open_manage_covers_dialog(),
        CoverCtxAction::SetKind(idx, kind) => app.set_selected_cover_kind(idx, kind),
        CoverCtxAction::EditDescription(idx, cur) => {
            app.dialogs.cover_desc_dialog = Some((idx, cur));
        }
        CoverCtxAction::ToggleAspectRatio => {
            app.settings.ui.cover_keep_aspect_ratio = !app.settings.ui.cover_keep_aspect_ratio;
            app.ui_rev = app.ui_rev.wrapping_add(1);
        }
    }
}

