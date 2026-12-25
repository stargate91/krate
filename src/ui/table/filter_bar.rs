use eframe::egui;

use crate::core::i18n::Strings;
use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, draw_inline_icon, small_icon_button};

pub(super) fn render_filter_bar(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        draw_inline_icon(ui, IconKind::Search, 14.0, ui.visuals().weak_text_color());
        ui.label(s.table_filter_label);
        let edit = egui::TextEdit::singleline(&mut app.ws.filter_query)
            .desired_width(250.0)
            .hint_text(s.table_filter_hint);
        let resp = ui.add(edit);
        if app.filter_focus_requested {
            resp.request_focus();
            app.filter_focus_requested = false;
        }
        if resp.changed() && app.settings.filter_auto_apply {
            app.ws.view_dirty = true;
        }
        if resp.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
            app.settings.record_filter_history(&app.ws.filter_query);
            app.ws.view_dirty = true;
        }
        resp.on_hover_text(s.table_filter_tooltip);

        if !app.settings.filter_history.is_empty() {
            let mut picked_hist: Option<String> = None;
            ui.menu_button("v", |ui| {
                let hist = app.settings.filter_history.clone();
                for h in hist {
                    if ui.button(&h).clicked() {
                        picked_hist = Some(h);
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("Filter history");
            if let Some(h) = picked_hist {
                app.ws.filter_query = h;
                app.ws.view_dirty = true;
            }
        }

        if !app.ws.filter_query.is_empty()
            && small_icon_button(ui, IconKind::Clear, true)
                .on_hover_text(s.table_clear_filter)
                .clicked()
        {
            app.ws.filter_query.clear();
            app.ws.view_dirty = true;
        }

        if ui
            .checkbox(&mut app.settings.filter_auto_apply, "Auto")
            .on_hover_text("Apply filter as you type (uncheck to apply on Enter)")
            .changed()
            && app.settings.filter_auto_apply
        {
            app.ws.view_dirty = true;
        }

        ui.separator();
        if ui
            .checkbox(&mut app.settings.show_only_dirty, s.table_modified_only)
            .changed()
        {
            app.ws.view_dirty = true;
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{} {}{}",
                    app.ws.visible_indices.len(),
                    s.table_matches_word,
                    if app.ws.manual_order_mode { " [Manual]" } else { "" }
                ))
                .small()
                .color(ui.visuals().weak_text_color()),
            );
        });
    });

    ui.separator();
}

