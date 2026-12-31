use eframe::egui;

use crate::ui::{ActiveDialog, KrateApp, StatusTotalsCache};

fn format_hms(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn format_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

pub fn show_status_bar(app: &mut KrateApp, ui: &mut egui::Ui) {
    let s = app.strings();
    let total = app.ws.tracks.len();
    let visible = app.ws.visible_indices.len();
    let selected = app.ws.selected_ids.len();
    let dirty = app.frame_dirty_count;
    let err_count = app.scan_error_log.len();

    let key = (app.ws.content_rev, visible, selected);
    if app.status_totals_cache.0 != key {
        let mut vis_secs = 0u64;
        let mut vis_bytes = 0u64;
        let mut sel_secs = 0u64;
        let mut sel_bytes = 0u64;
        for &idx in &app.ws.visible_indices {
            let tr = &app.ws.tracks[idx];
            vis_secs += tr.properties.duration_secs;
            vis_bytes += tr.file_size_bytes;
            if app.ws.selected_ids.contains(&tr.id) {
                sel_secs += tr.properties.duration_secs;
                sel_bytes += tr.file_size_bytes;
            }
        }
        app.status_totals_cache = (
            key,
            StatusTotalsCache {
                vis_count: visible,
                total_count: total,
                vis_secs,
                vis_bytes,
                sel_count: selected,
                sel_secs,
                sel_bytes,
            },
        );
    }
    let st = app.status_totals_cache.1;

    let tokens = rack_ui::theme_tokens(ui.ctx());
    egui::Panel::bottom("bottom_status_bar").show(ui, |ui| {
        ui.horizontal(|ui| {
            let mut summary = if st.sel_count > 0 {
                format!(
                    "{}: {} ({} | {})  |  {}: {}/{} ({} | {})",
                    s.status_selected,
                    st.sel_count,
                    format_hms(st.sel_secs),
                    format_mb(st.sel_bytes),
                    s.status_tracks,
                    st.vis_count,
                    st.total_count,
                    format_hms(st.vis_secs),
                    format_mb(st.vis_bytes),
                )
            } else {
                format!(
                    "{}: {}/{} ({} | {})  |  {}: 0",
                    s.status_tracks,
                    st.vis_count,
                    st.total_count,
                    format_hms(st.vis_secs),
                    format_mb(st.vis_bytes),
                    s.status_selected,
                )
            };
            if dirty > 0 {
                summary.push_str(&format!("  |  {}: {dirty}", s.status_modified));
            }
            ui.label(summary);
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
            } else if app.worker_status.io_active {
                let total_s = app.worker_status.io_total.max(1) as f32;
                let frac = (app.worker_status.io_done as f32 / total_s).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(170.0)
                        .text(format!(
                            "{}: {}/{}",
                            s.status_saving,
                            app.worker_status.io_done,
                            app.worker_status.io_total
                        )),
                );
            } else {
                ui.label(&app.status_message);
            }
        });
    });
}
