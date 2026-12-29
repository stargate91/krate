use eframe::egui;

use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, KrateApp};

fn format_mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

pub fn show_status_bar(app: &mut KrateApp, ui: &mut egui::Ui) {
    let s = app.strings();
    let total = app.ws.tracks.len();
    let visible = app.ws.visible_indices.len();
    let selected = app.ws.selected_ids.len();
    let dirty = app.frame_dirty_count;
    let err_count = app.scan_error_log.len();
    let player_status = app.player.status();

    if player_status.is_active && !player_status.is_paused {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
    if !player_status.is_active {
        app.player_scrub_secs = None;
    }

    let tokens = rack_ui::theme_tokens(ui.ctx());
    egui::Panel::bottom("bottom_status_bar").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(format!(
                "{}: {visible}/{total}  |  {}: {selected}  |  {}: {dirty}",
                s.status_tracks, s.status_selected, s.status_modified,
            ));
            if err_count > 0
                && ui
                    .small_button(
                        egui::RichText::new(format!("{}: {err_count}", s.status_errors))
                            .color(tokens.danger),
                    )
                    .clicked()
            {
                app.dialogs.active = ActiveDialog::ScanErrors;
            }
            ui.separator();

            if app.worker_status.scanning {
                let total_f = app.worker_status.scan_total.max(1) as f32;
                let frac = (app.worker_status.scan_done as f32 / total_f).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(170.0)
                        .text(format!(
                            "{}: {}/{}",
                            s.status_scanning,
                            app.worker_status.scan_done,
                            app.worker_status.scan_total
                        )),
                );
                if ui.small_button(s.btn_cancel).clicked() {
                    app.worker.cancel_current_scan();
                }
            } else if app.worker_status.saving {
                let total_s = app.worker_status.save_total.max(1) as f32;
                let frac = (app.worker_status.save_done as f32 / total_s).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(170.0)
                        .text(format!(
                            "{}: {}/{}",
                            s.status_saving,
                            app.worker_status.save_done,
                            app.worker_status.save_total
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
                        .on_hover_text(s.tip_volume);
                    if vol_resp.changed() {
                        app.player.set_volume(vol);
                    }

                    if small_icon_button(ui, IconKind::Stop, true)
                        .on_hover_text(s.tip_stop)
                        .clicked()
                    {
                        app.player.stop();
                        app.player_scrub_secs = None;
                    }

                    let pp_icon = if player_status.is_paused {
                        IconKind::Play
                    } else {
                        IconKind::Pause
                    };
                    if small_icon_button(ui, pp_icon, true)
                        .on_hover_text(s.tip_pause_resume)
                        .clicked()
                    {
                        app.player.toggle_pause();
                    }

                    let dur_f = player_status.duration_secs.max(1) as f32;
                    let mut pos_f = app
                        .player_scrub_secs
                        .unwrap_or(player_status.position_secs_f64 as f32)
                        .clamp(0.0, dur_f);
                    let display_pos = pos_f.round().max(0.0) as u64;
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {}",
                            format_mmss(display_pos),
                            format_mmss(player_status.duration_secs)
                        ))
                        .monospace()
                        .small(),
                    );
                    let pos_resp = ui
                        .scope(|ui| {
                            ui.spacing_mut().slider_width = 120.0;
                            ui.add(
                                egui::Slider::new(&mut pos_f, 0.0..=dur_f).show_value(false),
                            )
                        })
                        .inner;
                    if pos_resp.dragged() {
                        app.player_scrub_secs = Some(pos_f);
                    } else if pos_resp.drag_stopped() || pos_resp.changed() {
                        app.player.seek_secs_f64(pos_f as f64);
                        app.player_scrub_secs = None;
                    }

                    ui.label(egui::RichText::new(player_status.label).small().strong());
                });
            }
        });
    });
}
