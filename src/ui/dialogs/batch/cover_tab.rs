use eframe::egui;

use crate::core::actions::BatchAction;
use crate::core::i18n::Strings;
use crate::core::model::Track;
use crate::ui::dialogs::dialog_footer;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use super::action_editor::PatternFieldCtx;
use super::cover_editor::render_cover_action_editor;

pub(super) fn show_cover_actions_tab(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    let Some(cover_act) = app.dialogs.batch.current_cover_action() else {
        return;
    };

    let mut edited = cover_act;
    render_cover_action_editor(
        ui,
        s,
        "single_cov",
        &mut edited,
        Some(PatternFieldCtx {
            history: &app.settings.history.pattern_history,
            favorites: &mut app.settings.presets.favorite_patterns,
        }),
    );
    app.dialogs
        .batch
        .set_active_action(BatchAction::Cover(edited.clone()));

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
            app.dialogs
                .batch
                .draft
                .draft_group_actions
                .push(BatchAction::Cover(edited.clone()));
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
            app.worker.send(WorkerCommand::RunCoverBatch {
                tracks: targets,
                action: edited,
            });
            app.status_message = "Running cover batch action...".to_string();
        }
    });
}
