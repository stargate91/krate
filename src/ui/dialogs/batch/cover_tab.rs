use eframe::egui;

use crate::core::actions::BatchAction;
use crate::core::i18n::Strings;
use crate::core::model::Track;
use crate::ui::dialogs::dialog_footer;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use super::CoverBatchOp;
use super::action_editor::PatternFieldCtx;
use super::cover_editor::render_cover_action_editor;

pub(super) fn show_cover_actions_tab(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    let mut op = app.dialogs.batch.cover_op();
    let op_label = match op {
        CoverBatchOp::ImportFromFile => "Import cover from file",
        CoverBatchOp::ExportToFile => "Export cover to file",
        CoverBatchOp::AdjustCover => "Adjust cover (resize / format)",
        CoverBatchOp::SetProperties => "Set cover properties",
    };
    ui.horizontal(|ui| {
        ui.label(s.lbl_cover_op);
        egui::ComboBox::from_id_salt("cover_batch_op_combo")
            .selected_text(op_label)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut op, CoverBatchOp::ImportFromFile, "Import cover from file")
                    .clicked()
                {
                    app.dialogs.batch.set_cover_op(CoverBatchOp::ImportFromFile);
                }
                if ui
                    .selectable_value(&mut op, CoverBatchOp::ExportToFile, "Export cover to file")
                    .clicked()
                {
                    app.dialogs.batch.set_cover_op(CoverBatchOp::ExportToFile);
                }
                if ui
                    .selectable_value(
                        &mut op,
                        CoverBatchOp::AdjustCover,
                        "Adjust cover (resize / format)",
                    )
                    .clicked()
                {
                    app.dialogs.batch.set_cover_op(CoverBatchOp::AdjustCover);
                }
                if ui
                    .selectable_value(&mut op, CoverBatchOp::SetProperties, "Set cover properties")
                    .clicked()
                {
                    app.dialogs.batch.set_cover_op(CoverBatchOp::SetProperties);
                }
            });
    });

    ui.add_space(6.0);
    render_cover_action_editor(
        ui,
        s,
        "single_cov",
        &mut app.dialogs.batch.cover,
        Some(PatternFieldCtx {
            history: &app.settings.history.pattern_history,
            favorites: &mut app.settings.presets.favorite_patterns,
        }),
    );

    ui.separator();
    let targets: Vec<Track> = app.ws.target_tracks_for_tool().into_iter().cloned().collect();
    dialog_footer(ui, |ui| {
        if ui.button(s.btn_close).clicked() {
            app.dialogs.active = ActiveDialog::None;
        }
        if ui
            .button(s.btn_add_to_chain)
            .on_hover_text(s.tip_add_to_chain)
            .clicked()
        {
            let act = BatchAction::Cover(app.dialogs.batch.current_cover_action());
            app.dialogs.batch.draft.draft_group_actions.push(act);
            app.dialogs.batch.draft.group_editor_open = true;
            app.dialogs.active = ActiveDialog::BatchActions;
        }
        if ui
            .add_enabled(
                !targets.is_empty(),
                egui::Button::new(format!("{} ({})", s.btn_run_cover_action, targets.len())),
            )
            .clicked()
        {
            let action = app.dialogs.batch.current_cover_action();
            app.worker.send(WorkerCommand::RunCoverBatch {
                tracks: targets,
                action,
            });
            app.status_message = "Running cover batch action...".to_string();
        }
    });
}

