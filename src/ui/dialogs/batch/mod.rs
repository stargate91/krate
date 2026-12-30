mod action_editor;
mod cover_editor;
mod cover_tab;
mod group_draft;
mod group_modals;
mod groups_tab;
mod quick_action;
mod registry;
mod state;

use eframe::egui;

use crate::core::actions::ActionGroup;
use crate::ui::{ActiveDialog, KrateApp};

use groups_tab::show_action_groups_window;

pub use quick_action::show_quick_action;
pub use state::{BatchDialogState, BatchTab};
use state::{CleanupOp, CoverBatchOp};

pub fn show_batch_actions(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_groups: Vec<ActionGroup> = Vec::new();

    show_action_groups_window(app, s, ctx, &mut open, &mut should_apply_groups);

    if !should_apply_groups.is_empty() {
        match app.execute_action_groups(&should_apply_groups) {
            Ok(total_count) => {
                app.status_message =
                    format!("Action Group(s): {total_count} field change(s) applied.");
                app.dialogs.active = ActiveDialog::None;
            }
            Err(err) => {
                tracing::warn!(error = %err, "Action group execution failed");
                app.dialogs.batch.error = Some(err);
            }
        }
    } else if !open {
        app.dialogs.batch.draft.cancel_group_draft();
        app.dialogs.active = ActiveDialog::None;
    }
}
