use eframe::egui;

use crate::core::online_http::configure_http_client;
use crate::ui::KrateApp;

pub(super) fn show_networking_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    let mut changed = false;
    ui.strong("HTTP Connection");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("Connection timeout (seconds):");
        let mut secs = app.settings.network.timeout_secs.clamp(3, 120) as u32;
        if ui
            .add(egui::DragValue::new(&mut secs).range(3..=120).suffix(" s"))
            .changed()
        {
            app.settings.network.timeout_secs = secs as u64;
            changed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.label("User-Agent override:");
        if ui
            .add(
                egui::TextEdit::singleline(&mut app.settings.network.user_agent)
                    .desired_width(240.0)
                    .hint_text("blank = Krate/0.1.0"),
            )
            .changed()
        {
            changed = true;
        }
    });

    ui.add_space(8.0);
    ui.separator();
    ui.strong("Proxy Server");
    ui.add_space(4.0);
    if ui
        .checkbox(&mut app.settings.network.proxy_enabled, "Use HTTP / SOCKS proxy")
        .changed()
    {
        changed = true;
    }
    ui.add_enabled_ui(app.settings.network.proxy_enabled, |ui| {
        ui.horizontal(|ui| {
            ui.label("Proxy URL:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut app.settings.network.proxy_url)
                        .desired_width(260.0)
                        .hint_text("http://127.0.0.1:8888"),
                )
                .changed()
            {
                changed = true;
            }
        });
    });

    if changed {
        configure_http_client(&app.settings.network);
    }
}

