use eframe::egui;

use crate::ui::KrateApp;
use crate::ui::icons::{IconKind, small_icon_button};

fn format_mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

pub fn show_status_bar(app: &mut KrateApp, ui: &mut egui::Ui) {
    let total = app.tracks.len();
    let visible = app.visible_indices.len();
    let selected = app.selected_ids.len();
    let dirty = app.dirty_count();
    let player_status = app.player.status();

    if player_status.is_active && !player_status.is_paused {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }

    egui::Panel::bottom("bottom_status_bar").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(format!(
                "Sávok: {visible}/{total}  |  Kijelölt: {selected}  |  Módosított: {dirty}"
            ));
            ui.separator();

            if app.worker_status.scanning {
                let total_f = app.worker_status.scan_total.max(1) as f32;
                let frac = (app.worker_status.scan_done as f32 / total_f).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(170.0)
                        .text(format!(
                            "Beolvasás: {}/{}",
                            app.worker_status.scan_done, app.worker_status.scan_total
                        )),
                );
                if ui.small_button("Mégse").clicked() {
                    app.worker.cancel_current_scan();
                }
            } else if app.worker_status.saving {
                let total_s = app.worker_status.save_total.max(1) as f32;
                let frac = (app.worker_status.save_done as f32 / total_s).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(170.0)
                        .text(format!(
                            "Mentés: {}/{}",
                            app.worker_status.save_done, app.worker_status.save_total
                        )),
                );
            } else {
                ui.label(&app.status_message);
            }

            if player_status.is_active {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut vol = app.player.volume();
                    let vol_resp = ui
                        .scope(|ui| {
                            ui.spacing_mut().slider_width = 60.0;
                            ui.add(egui::Slider::new(&mut vol, 0.0..=1.0).show_value(false))
                        })
                        .inner
                        .on_hover_text("Hangerő");
                    if vol_resp.changed() {
                        app.player.set_volume(vol);
                    }

                    if small_icon_button(ui, IconKind::Stop, true)
                        .on_hover_text("Lejátszás leállítása")
                        .clicked()
                    {
                        app.player.stop();
                    }

                    let pp_icon = if player_status.is_paused {
                        IconKind::Play
                    } else {
                        IconKind::Pause
                    };
                    if small_icon_button(ui, pp_icon, true)
                        .on_hover_text("Szünet / Folytatás")
                        .clicked()
                    {
                        app.player.toggle_pause();
                    }

                    let dur = player_status.duration_secs.max(1);
                    let mut pos_f = player_status.position_secs.min(dur) as f32;
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {}",
                            format_mmss(player_status.position_secs),
                            format_mmss(player_status.duration_secs)
                        ))
                        .monospace()
                        .small(),
                    );
                    let pos_resp = ui
                        .scope(|ui| {
                            ui.spacing_mut().slider_width = 110.0;
                            ui.add(
                                egui::Slider::new(&mut pos_f, 0.0..=(dur as f32))
                                    .show_value(false),
                            )
                        })
                        .inner;
                    if pos_resp.changed() {
                        app.player.seek_secs(pos_f as u64);
                    }

                    ui.label(
                        egui::RichText::new(player_status.label)
                            .small()
                            .strong(),
                    );
                });
            }
        });
    });
}
