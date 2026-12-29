mod track_matcher;

use eframe::egui;
use egui_extras::{Column, TableBuilder};

use crate::core::bandcamp::BandcampSearchOptions;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::itunes::ItunesSearchOptions;
use crate::core::model::CoverArt;
pub use crate::core::online_types::OnlineImportFields;
use crate::core::online_types::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineProvider,
};
use crate::ui::cover_preview::show_cover_lightbox_window;
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use track_matcher::{ensure_mb_cover_zoom_texture, render_adjust_tags_view};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnlineSearchStep {
    #[default]
    SearchBy,
    ResultsList,
    AdjustTags,
}

pub struct OnlineSearchDialogState {
    pub step: OnlineSearchStep,
    pub provider: OnlineProvider,
    pub artist_query: String,
    pub album_query: String,
    pub loading: bool,
    pub results: Vec<MbReleaseSummary>,
    pub selected_result_idx: Option<usize>,
    pub selected_detail: Option<MbReleaseDetail>,
    pub selected_match_pos: usize,
    pub covers: Vec<CoverArt>,
    pub cover_preview_idx: usize,
    pub cover_resolution: CoverResolution,
    pub fetch_all_covers: bool,
    pub cover_texture: Option<(String, egui::TextureHandle)>,
    pub cover_zoom_texture: Option<(String, egui::TextureHandle)>,
    pub fetch_cover: bool,
    pub apply_cover: bool,
    pub cover_only_mode: bool,
    pub cover_zoom_open: bool,
    pub discogs_mode: DiscogsSearchMode,
    pub itunes_opts: ItunesSearchOptions,
    pub bandcamp_opts: BandcampSearchOptions,
    pub last_provider: OnlineProvider,
    pub import_fields: OnlineImportFields,
    pub error: Option<String>,
    pub local_track_ids: Vec<Option<u64>>,
    pub track_offset: usize,
}

impl Default for OnlineSearchDialogState {
    fn default() -> Self {
        Self {
            step: OnlineSearchStep::SearchBy,
            provider: OnlineProvider::MusicBrainz,
            artist_query: String::new(),
            album_query: String::new(),
            loading: false,
            results: Vec::new(),
            selected_result_idx: None,
            selected_detail: None,
            selected_match_pos: 0,
            covers: Vec::new(),
            cover_preview_idx: 0,
            cover_resolution: CoverResolution::Original,
            fetch_all_covers: false,
            cover_texture: None,
            cover_zoom_texture: None,
            fetch_cover: true,
            apply_cover: true,
            cover_only_mode: false,
            cover_zoom_open: false,
            discogs_mode: DiscogsSearchMode::ArtistAlbum,
            itunes_opts: ItunesSearchOptions::default(),
            bandcamp_opts: BandcampSearchOptions::default(),
            last_provider: OnlineProvider::MusicBrainz,
            import_fields: OnlineImportFields::default(),
            error: None,
            local_track_ids: Vec::new(),
            track_offset: 0,
        }
    }
}

pub(super) fn left_cell_label(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    text: impl Into<egui::WidgetText>,
) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add(egui::Label::new(text).truncate());
        },
    );
}

pub(super) fn left_cell_selectable(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    selected: bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            ui.selectable_label(selected, text)
        },
    )
    .inner
}

fn dispatch_search(app: &mut KrateApp) {
    let sample_path = app
        .dialogs
        .online
        .local_track_ids
        .iter()
        .flatten()
        .next()
        .and_then(|id| app.ws.track_by_id(*id).map(|tr| tr.path.clone()));
    let track_durations_secs: Vec<u64> = app
        .dialogs
        .online
        .local_track_ids
        .iter()
        .flatten()
        .filter_map(|id| {
            app.ws
                .track_by_id(*id)
                .map(|tr| tr.properties.duration_secs)
        })
        .collect();
    app.dialogs.online.last_provider = app.dialogs.online.provider.clone();
    app.dialogs.online.loading = true;
    app.dialogs.online.error = None;
    app.dialogs.online.results.clear();
    app.dialogs.online.selected_result_idx = None;
    app.dialogs.online.selected_detail = None;
    app.dialogs.online.covers.clear();
    app.dialogs.online.cover_preview_idx = 0;
    app.dialogs.online.cover_texture = None;
    app.dialogs.online.cover_zoom_texture = None;
    app.dialogs.online.step = OnlineSearchStep::ResultsList;
    app.worker.send(WorkerCommand::SearchOnline {
        provider: app.dialogs.online.provider.clone(),
        artist: app.dialogs.online.artist_query.clone(),
        album: app.dialogs.online.album_query.clone(),
        discogs_mode: app.dialogs.online.discogs_mode,
        itunes_opts: app.dialogs.online.itunes_opts.clone(),
        bandcamp_opts: app.dialogs.online.bandcamp_opts.clone(),
        sample_path,
        track_durations_secs,
        web_sources: app.definitions.web_sources.clone(),
        cache_db_path: app
            .settings
            .library_enabled
            .then(crate::core::platform::default_library_db_path),
    });
}

fn dispatch_fetch_release(app: &mut KrateApp, rel_id: String, force_all_covers: bool) {
    app.dialogs.online.loading = true;
    app.dialogs.online.error = None;
    app.dialogs.online.track_offset = 0;
    app.dialogs.online.selected_match_pos = 0;
    app.dialogs.online.cover_preview_idx = 0;
    app.dialogs.online.cover_texture = None;
    app.dialogs.online.cover_zoom_texture = None;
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

pub fn show_online_search_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_release = false;

    let screen = ctx.content_rect();
    let (win_id, win_title, default_size, min_size, max_size) = match app.dialogs.online.step {
        OnlineSearchStep::SearchBy => {
            let src_desc = if app.dialogs.online.provider == OnlineProvider::Discogs {
                format!("Discogs ({})", app.dialogs.online.discogs_mode.label())
            } else {
                app.dialogs.online.provider.label()
            };
            (
                "online_step_search_v2",
                format!("Search by — {src_desc}"),
                egui::vec2(390.0, 140.0),
                egui::vec2(320.0, 120.0),
                egui::vec2(580.0, 260.0),
            )
        }
        OnlineSearchStep::ResultsList => (
            "online_step_results_v3",
            "List of search results...".to_string(),
            egui::vec2(900.0, 420.0),
            egui::vec2(620.0, 260.0),
            screen.size() * 0.92,
        ),
        OnlineSearchStep::AdjustTags => {
            let sub = app
                .dialogs
                .online
                .selected_detail
                .as_ref()
                .map(|d| format!("{}: {} - {}", app.dialogs.online.provider.label(), d.artist, d.title))
                .unwrap_or_else(|| "Adjust tag information".to_string());
            (
                "online_step_adjust_v2",
                sub,
                egui::vec2(960.0, 560.0),
                egui::vec2(740.0, 440.0),
                screen.size() * 0.94,
            )
        }
    };

    let clamped_default = egui::vec2(
        default_size.x.min(max_size.x.max(min_size.x)),
        default_size.y.min(max_size.y.max(min_size.y)),
    );
    let default_pos = screen.center() - clamped_default * 0.5;

    egui::Window::new(win_title)
        .id(egui::Id::unique(win_id))
        .open(&mut open)
        .default_pos(default_pos)
        .default_size(clamped_default)
        .min_size(min_size)
        .max_size(max_size)
        .resizable(true)
        .show(ctx, |ui| match app.dialogs.online.step {
            OnlineSearchStep::SearchBy => render_step_search_by(app, s, ui),
            OnlineSearchStep::ResultsList => render_step_results_list(app, s, ctx, ui),
            OnlineSearchStep::AdjustTags => {
                render_step_adjust_tags(app, s, ctx, ui, &mut should_apply_release);
            }
        });

    if app.dialogs.online.cover_zoom_open
        && let Some(art) = app
            .dialogs
            .online
            .covers
            .get(app.dialogs.online.cover_preview_idx)
            .cloned()
        && let Some(detail) = app.dialogs.online.selected_detail.clone()
    {
        let tex_key = format!("{}_{}", detail.id, app.dialogs.online.cover_preview_idx);
        if let Some(tex_id) =
            ensure_mb_cover_zoom_texture(&mut app.dialogs.online, ctx, &art, &tex_key)
        {
            show_cover_lightbox_window(
                ctx,
                "Cover Art Preview",
                tex_id,
                &art,
                520.0,
                &mut app.dialogs.online.cover_zoom_open,
            );
        } else {
            app.dialogs.online.cover_zoom_open = false;
            app.dialogs.online.error = Some("Failed decoding cover image for zoom preview.".to_string());
        }
    }

    if should_apply_release {
        app.apply_selected_online_release();
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn render_step_search_by(app: &mut KrateApp, s: &crate::core::i18n::Strings, ui: &mut egui::Ui) {
    let mut start_search = false;
    let label_w = 88.0;

    if !matches!(
        app.dialogs.online.provider,
        OnlineProvider::AcoustId | OnlineProvider::GnuDb
    ) {
        let hide_artist = app.dialogs.online.provider == OnlineProvider::Discogs
            && app.dialogs.online.discogs_mode == DiscogsSearchMode::ReleaseId;
        if !hide_artist {
            ui.horizontal(|ui| {
                ui.add_sized([label_w, 20.0], egui::Label::new(s.lbl_artist));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.online.artist_query)
                        .desired_width(f32::INFINITY)
                        .hint_text("artist name"),
                );
                if r.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                    start_search = true;
                }
            });
            ui.add_space(4.0);
        }
        let (sec_lbl, sec_hint) = match &app.dialogs.online.provider {
            OnlineProvider::Discogs => (
                app.dialogs.online.discogs_mode.secondary_label(),
                app.dialogs.online.discogs_mode.secondary_hint(),
            ),
            OnlineProvider::MusicBrainz => (s.lbl_album_barcode, s.hint_album_barcode),
            OnlineProvider::Bandcamp => ("Album / Track:", "album or track title"),
            _ => ("Album:", "album title"),
        };
        ui.horizontal(|ui| {
            ui.add_sized([label_w, 20.0], egui::Label::new(sec_lbl));
            let r2 = ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.online.album_query)
                    .desired_width(f32::INFINITY)
                    .hint_text(sec_hint),
            );
            if r2.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                start_search = true;
            }
        });
    } else if app.dialogs.online.provider == OnlineProvider::AcoustId {
        ui.horizontal(|ui| {
            ui.add_sized([label_w, 20.0], egui::Label::new("Audio file:"));
            let track_lbl = app
                .dialogs
                .online
                .local_track_ids
                .iter()
                .flatten()
                .next()
                .and_then(|id| app.ws.track_by_id(*id))
                .map(|t| t.file_name.as_str())
                .unwrap_or("(no track selected)");
            ui.add(egui::Label::new(track_lbl).truncate());
        });
    } else {
        ui.horizontal(|ui| {
            ui.add_sized([label_w, 20.0], egui::Label::new("Local tracks:"));
            let cnt = app.dialogs.online.local_track_ids.iter().flatten().count();
            ui.label(format!("{cnt} track(s) for CD TOC lookup"));
        });
    }

    if let Some(err) = &app.dialogs.online.error {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ui.ctx()).danger));
    }

    ui.add_space(6.0);
    ui.separator();
    dialog_footer(ui, |ui| {
        if ui.button(s.btn_cancel).clicked() {
            app.dialogs.active = ActiveDialog::None;
        }
        if ui
            .add_enabled(!app.dialogs.online.loading, egui::Button::new("Next >"))
            .clicked()
        {
            start_search = true;
        }
    });

    if start_search {
        dispatch_search(app);
    }
}

fn render_step_results_list(
    app: &mut KrateApp,
    s: &crate::core::i18n::Strings,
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
                    .column(Column::initial(64.0).at_least(48.0).clip(true)) // Cover
                    .column(Column::initial(120.0).at_least(65.0).clip(true)) // Artist
                    .column(Column::initial(160.0).at_least(80.0).clip(true)) // Album
                    .column(Column::initial(175.0).at_least(80.0).clip(true)) // Format
                    .column(Column::exact(46.0).clip(true)) // Year
                    .column(Column::initial(95.0).at_least(55.0).clip(true)) // Label
                    .column(Column::initial(78.0).at_least(50.0).clip(true)) // Catalog
                    .column(Column::initial(68.0).at_least(50.0).clip(true)) // Country
                    .column(Column::remainder().at_least(90.0).clip(true)) // Barcode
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

fn render_step_adjust_tags(
    app: &mut KrateApp,
    s: &crate::core::i18n::Strings,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    should_apply_release: &mut bool,
) {
    let target_count = app.dialogs.online.local_track_ids.iter().flatten().count();
    let can_apply = app.dialogs.online.selected_detail.is_some() && target_count > 0;
    let mut go_back = false;
    let mut fetch_all_covers_now = false;
    let can_fetch_all = !app.dialogs.online.loading
        && matches!(
            app.dialogs.online.provider,
            OnlineProvider::MusicBrainz | OnlineProvider::AcoustId | OnlineProvider::Discogs
        )
        && app.dialogs.online.selected_detail.is_some();

    dialog_bottom_panel(ui, "online_adjust_footer", |ui| {
        if app.dialogs.online.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(s.lbl_mb_loading);
            });
        }
        if let Some(err) = &app.dialogs.online.error {
            ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger));
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.menu_button("Utils", |ui| {
            if ui.button("Select all metadata fields").clicked() {
                app.dialogs.online.import_fields = OnlineImportFields::all(true);
                app.dialogs.online.apply_cover = true;
                ui.close();
            }
            if ui.button("Unselect all metadata fields").clicked() {
                app.dialogs.online.import_fields = OnlineImportFields::all(false);
                app.dialogs.online.apply_cover = false;
                ui.close();
            }
            ui.separator();
            ui.checkbox(&mut app.dialogs.online.cover_only_mode, "Cover-only mode");
            if can_fetch_all && ui.button("Fetch all covers for this release").clicked() {
                fetch_all_covers_now = true;
                ui.close();
            }
        });

        if let Some(url) = app
            .dialogs
            .online
            .selected_detail
            .as_ref()
            .map(|d| d.release_url.trim())
            .filter(|u| !u.is_empty())
        {
            let link_lbl = format!("This album on {}", app.dialogs.online.provider.label());
            ui.hyperlink_to(link_lbl, url);
        }

        dialog_footer(ui, |ui| {
            if ui.button(s.btn_cancel).clicked() {
                app.dialogs.active = ActiveDialog::None;
            }
            if ui
                .add_enabled(can_apply, egui::Button::new("OK"))
                .clicked()
            {
                *should_apply_release = true;
            }
            if ui.button("< Back").clicked() {
                go_back = true;
            }
        });
        });
    });

    render_adjust_tags_view(&mut app.dialogs.online, &app.ws, s, ctx, ui);

    if go_back {
        app.dialogs.online.error = None;
        app.dialogs.online.step = OnlineSearchStep::ResultsList;
    } else if fetch_all_covers_now
        && let Some(rel_id) = app
            .dialogs
            .online
            .selected_detail
            .as_ref()
            .map(|d| d.id.clone())
    {
        dispatch_fetch_release(app, rel_id, true);
    }
}
