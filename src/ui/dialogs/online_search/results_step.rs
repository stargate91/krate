use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::i18n::Strings;
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use super::state::OnlineSearchStep;

pub(super) fn dispatch_fetch_release(
    app: &mut KrateApp,
    rel_id: String,
    force_all_covers: bool,
) {
    app.dialogs.online.reset_for_release_fetch();
    app.worker.send(WorkerCommand::FetchOnlineRelease {
        provider: app.dialogs.online.provider.clone(),
        id: rel_id,
        fetch_cover: true,
        mb_cover_resolution: app.dialogs.online.cover_resolution,
        mb_fetch_all_covers: force_all_covers || app.dialogs.online.fetch_all_covers,
        discogs_multi_cover: force_all_covers,
        itunes_opts: app.dialogs.online.itunes_opts.clone(),
        bandcamp_opts: app.dialogs.online.bandcamp_opts.clone(),
        web_sources: app.definitions.web_sources.clone(),
        cache_db_path: app
            .settings
            .library_enabled
            .then(crate::core::platform::default_library_db_path),
    });
}

pub(super) fn render_step_results_list(
    app: &mut KrateApp,
    s: &Strings,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
) {
    if app.dialogs.online.loading {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(s.lbl_mb_loading);
        });
    } else {
        ui.label(format!(
            "There are {} search result(s) from {}. Please choose one:",
            app.dialogs.online.results.len(),
            app.dialogs.online.provider.label()
        ));
    }

    if let Some(err) = &app.dialogs.online.error {
        ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger));
    }

    if !app.dialogs.online.loading
        && app.dialogs.online.selected_result_idx.is_none()
        && !app.dialogs.online.results.is_empty()
    {
        app.dialogs.online.selected_result_idx = Some(0);
    }

    let mut fetch_selected = false;
    let mut go_back = false;

    let selected_rel = app
        .dialogs
        .online
        .selected_result_idx
        .and_then(|i| app.dialogs.online.results.get(i));
    let can_next = !app.dialogs.online.loading && selected_rel.is_some();
    let preview_url_opt = selected_rel
        .map(|r| r.preview_url.trim().to_string())
        .filter(|u| !u.is_empty());

    dialog_bottom_panel(ui, "online_results_footer", |ui| {
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(preview_url_opt.is_some(), egui::Button::new("Preview"))
                .on_hover_text("Open selected release page in browser")
                .clicked()
                && let Some(url) = preview_url_opt
                && let Err(e) = open::that(&url)
            {
                tracing::warn!(url = %url, error = %e, "Failed opening preview URL");
                app.dialogs.online.error = Some(format!("Failed opening preview URL: {e}"));
            }

            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui
                    .add_enabled(can_next, egui::Button::new("Next >"))
                    .clicked()
                {
                    fetch_selected = true;
                }
                if ui
                    .add_enabled(!app.dialogs.online.loading, egui::Button::new("< Back"))
                    .clicked()
                {
                    go_back = true;
                }
            });
        });
    });

    ui.add_space(4.0);
    let list_outer_w = ui.available_width();
    let list_outer_h = (ui.available_height() - 2.0).max(180.0);

    ui.allocate_ui_with_layout(
        egui::vec2(list_outer_w, list_outer_h),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let inner_w = ui.available_width();
                let inner_h = ui.available_height().max(180.0);
                ui.set_min_size(egui::vec2(inner_w, inner_h));

                if app.dialogs.online.results.is_empty() && !app.dialogs.online.loading {
                    ui.label(
                        egui::RichText::new(
                            "No results found. Click '< Back' to refine your search.",
                        )
                        .color(ui.visuals().weak_text_color()),
                    );
                    return;
                }

                TableBuilder::new(ui)
                    .id_salt("online_results_table")
                    .striped(true)
                    .resizable(true)
                    .sense(egui::Sense::click())
                    .auto_shrink([false, false])
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::initial(64.0).at_least(48.0).clip(true))
                    .column(Column::initial(120.0).at_least(65.0).clip(true))
                    .column(Column::initial(160.0).at_least(80.0).clip(true))
                    .column(Column::initial(175.0).at_least(80.0).clip(true))
                    .column(Column::exact(46.0).clip(true))
                    .column(Column::initial(95.0).at_least(55.0).clip(true))
                    .column(Column::initial(78.0).at_least(50.0).clip(true))
                    .column(Column::initial(68.0).at_least(50.0).clip(true))
                    .column(Column::remainder().at_least(90.0).clip(true))
                    .header(22.0, |mut header| {
                        for h in [
                            "Cover", "Artist", "Album", "Format", "Year", "Label", "Catalog",
                            "Country", "Barcode",
                        ] {
                            header.col(|ui| {
                                ui.strong(h);
                            });
                        }
                    })
                    .body(|body| {
                        let results = &app.dialogs.online.results;
                        body.rows(22.0, results.len(), |mut row| {
                            let idx = row.index();
                            let rel = &results[idx];
                            let selected = app.dialogs.online.selected_result_idx == Some(idx);
                            row.set_selected(selected);

                            let cover_txt = if !rel.cover_info.is_empty() {
                                rel.cover_info.as_str()
                            } else {
                                "—"
                            };
                            let fmt_txt = if !rel.format.is_empty() {
                                rel.format.clone()
                            } else if rel.track_count > 0 {
                                format!("{} tracks", rel.track_count)
                            } else {
                                String::new()
                            };

                            for text in [
                                cover_txt,
                                rel.artist.as_str(),
                                rel.title.as_str(),
                                fmt_txt.as_str(),
                                rel.date.as_str(),
                                rel.label.as_str(),
                                rel.catalog_no.as_str(),
                                rel.country.as_str(),
                                rel.barcode.as_str(),
                            ] {
                                row.col(|ui| {
                                    ui.add(egui::Label::new(text).truncate().selectable(false));
                                });
                            }

                            let resp = row.response();
                            if resp.clicked() {
                                app.dialogs.online.selected_result_idx = Some(idx);
                            }
                            if resp.double_clicked() && !app.dialogs.online.loading {
                                app.dialogs.online.selected_result_idx = Some(idx);
                                fetch_selected = true;
                            }
                        });
                    });
            });
        },
    );

    if go_back {
        app.dialogs.online.error = None;
        app.dialogs.online.step = OnlineSearchStep::SearchBy;
    } else if fetch_selected
        && let Some(idx) = app.dialogs.online.selected_result_idx
        && let Some(rel) = app.dialogs.online.results.get(idx)
    {
        let rel_id = rel.id.clone();
        dispatch_fetch_release(app, rel_id, false);
    }
}

