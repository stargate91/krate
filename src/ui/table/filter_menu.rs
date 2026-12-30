use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::pattern::{
    COMMON_TAG_FIELDS, EXTENDED_TAG_FIELDS, INFO_PLACEHOLDER_FIELDS, PATTERN_FUNCTION_SNIPPETS,
};
use crate::ui::scrollbar::krate_scroll_vertical;

pub enum FilterMenuAction {
    Insert { text: String, cursor_back: usize },
    OpenManageHistory,
    ToggleAutoApply,
}

pub fn render_filter_helper_menu_button(
    ui: &mut egui::Ui,
    s: &Strings,
    id_salt: &str,
    include_history_and_auto: bool,
    auto_apply: bool,
) -> Option<FilterMenuAction> {
    let mut action: Option<FilterMenuAction> = None;
    let resp = ui
        .menu_button("▸", |ui| {
            ui.set_min_width(185.0);

            for &field in COMMON_TAG_FIELDS {
                if ui.button(field).clicked() {
                    action = Some(FilterMenuAction::Insert {
                        text: format!("%{field}%"),
                        cursor_back: 0,
                    });
                    ui.close();
                }
            }

            ui.separator();

            ui.menu_button(s.filter_extended_fields, |ui| {
                ui.set_min_width(210.0);
                krate_scroll_vertical(ui, (id_salt, "ext_fields_scroll"), Some(440.0), |ui| {
                    for &field in EXTENDED_TAG_FIELDS {
                        if ui.button(field).clicked() {
                            action = Some(FilterMenuAction::Insert {
                                text: format!("%{field}%"),
                                cursor_back: 0,
                            });
                            ui.close();
                        }
                    }
                });
            });

            ui.menu_button(s.filter_info_fields, |ui| {
                ui.set_min_width(200.0);
                krate_scroll_vertical(ui, (id_salt, "info_fields_scroll"), Some(440.0), |ui| {
                    for &field in INFO_PLACEHOLDER_FIELDS {
                        if ui.button(field).clicked() {
                            action = Some(FilterMenuAction::Insert {
                                text: format!("%_{field}%"),
                                cursor_back: 0,
                            });
                            ui.close();
                        }
                    }
                });
            });

            ui.menu_button(s.filter_functions, |ui| {
                ui.set_min_width(200.0);
                krate_scroll_vertical(ui, (id_salt, "functions_scroll"), Some(440.0), |ui| {
                    for &(label, snippet, cursor_back) in PATTERN_FUNCTION_SNIPPETS {
                        if ui.button(label).clicked() {
                            action = Some(FilterMenuAction::Insert {
                                text: snippet.to_string(),
                                cursor_back,
                            });
                            ui.close();
                        }
                    }
                });
            });

            if include_history_and_auto {
                ui.separator();
                if ui.button(s.filter_manage_history).clicked() {
                    action = Some(FilterMenuAction::OpenManageHistory);
                    ui.close();
                }
                let mut auto_checked = auto_apply;
                if ui.checkbox(&mut auto_checked, s.filter_auto_apply).changed() {
                    action = Some(FilterMenuAction::ToggleAutoApply);
                    ui.close();
                }
            }
        })
        .response;
    resp.on_hover_text(s.filter_builder_tip);
    action
}
