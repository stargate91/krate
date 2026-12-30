use std::path::PathBuf;

use eframe::egui;

use crate::ui::KrateApp;

pub(super) fn render_directory_switcher(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.label(egui::RichText::new("Directory").small());
    let mut picked_recent: Option<PathBuf> = None;
    let dir_full = app
        .settings
        .history
        .last_folder
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            app.last_scan_paths.first().map(|p| {
                if p.is_dir() {
                    p.display().to_string()
                } else {
                    p.parent()
                        .map(|par| par.display().to_string())
                        .unwrap_or_default()
                }
            })
        })
        .or_else(|| {
            app.ws
                .tracks
                .first()
                .and_then(|t| t.path.parent())
                .map(|p| p.display().to_string())
        })
        .unwrap_or_default();
    let dir_label = if dir_full.is_empty() {
        "(No folder)".to_string()
    } else {
        dir_full.clone()
    };
    egui::ComboBox::from_id_salt("tag_panel_dir_combo")
        .width(ui.available_width())
        .wrap_mode(egui::TextWrapMode::Truncate)
        .selected_text(dir_label)
        .show_ui(ui, |ui| {
            if app.settings.history.recent_folders.is_empty() {
                ui.add_enabled(false, egui::Label::new("(No recent folders)"));
            } else {
                for rec in &app.settings.history.recent_folders {
                    let selected = rec.eq_ignore_ascii_case(&dir_full);
                    if ui.selectable_label(selected, rec).clicked() {
                        picked_recent = Some(PathBuf::from(rec));
                        ui.close();
                    }
                }
            }
        })
        .response
        .on_hover_text(&dir_full);
    if let Some(p) = picked_recent {
        app.scan_paths(vec![p], false);
    }
}

