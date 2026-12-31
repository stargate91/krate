use eframe::egui;

use crate::core::online_http::configure_http_client;
use crate::ui::KrateApp;

pub(super) fn show_networking_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    let mut changed = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("HTTP Connection");
        ui.add_space(4.0);
        egui::Grid::new("opt_net_http_grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label("Connection timeout:");
                let mut secs = app.settings.network.timeout_secs.clamp(3, 120) as u32;
                if ui
                    .add(egui::DragValue::new(&mut secs).range(3..=120).suffix(" s"))
                    .changed()
                {
                    app.settings.network.timeout_secs = secs as u64;
                    changed = true;
                }
                ui.end_row();

                ui.label("User-Agent override:");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut app.settings.network.user_agent)
                            .desired_width(260.0)
                            .hint_text("blank = Krate/0.1.0"),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.end_row();
            });
    });

    ui.add_space(8.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Proxy Server");
        ui.add_space(4.0);
        if ui
            .checkbox(&mut app.settings.network.proxy_enabled, "Use HTTP / SOCKS proxy")
            .changed()
        {
            changed = true;
        }
        ui.indent("opt_net_proxy_indent", |ui| {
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
        });
    });

    if changed {
        configure_http_client(&app.settings.network);
    }
}

