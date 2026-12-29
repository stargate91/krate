mod track_matcher;

use eframe::egui;

use crate::core::bandcamp::BandcampSearchOptions;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::itunes::ItunesSearchOptions;
use crate::core::model::CoverArt;
pub use crate::core::online_types::OnlineImportFields;
use crate::core::online_types::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineProvider,
};
use crate::ui::cover_preview::show_cover_lightbox_window;
use crate::ui::dialogs::dialog_footer;
use crate::ui::scrollbar::krate_scroll_vertical;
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
            cover_resolution: CoverResolution::Medium500,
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
        discogs_token: app.settings.discogs_token.clone(),
        itunes_opts: app.dialogs.online.itunes_opts.clone(),
        bandcamp_opts: app.dialogs.online.bandcamp_opts.clone(),
        acoustid_api_key: app.settings.acoustid_api_key.clone(),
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
        discogs_token: app.settings.discogs_token.clone(),
        discogs_multi_cover: force_all_covers || app.settings.discogs_fetch_all_covers,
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

    let (win_title, default_w) = match app.dialogs.online.step {
        OnlineSearchStep::SearchBy => {
            let src_desc = if app.dialogs.online.provider == OnlineProvider::Discogs {
                format!("Discogs ({})", app.dialogs.online.discogs_mode.label())
            } else {
                app.dialogs.online.provider.label()
            };
            (format!("Search by — {src_desc}"), 380.0)
        }
        OnlineSearchStep::ResultsList => ("List of search results...".to_string(), 700.0),
        OnlineSearchStep::AdjustTags => {
            let sub = app
                .dialogs
                .online
                .selected_detail
                .as_ref()
                .map(|d| format!("{}: {} - {}", app.dialogs.online.provider.label(), d.artist, d.title))
                .unwrap_or_else(|| "Adjust tag information".to_string());
            (sub, 860.0)
        }
    };

    egui::Window::new(win_title)
        .id(egui::Id::unique("online_tag_source_wizard"))
        .open(&mut open)
        .default_width(default_w)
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

    egui::Grid::new("online_search_by_grid")
        .num_columns(2)
        .spacing([10.0, 8.0])
        .show(ui, |ui| {
            if !matches!(
                app.dialogs.online.provider,
                OnlineProvider::AcoustId | OnlineProvider::GnuDb
            ) {
                let hide_artist = app.dialogs.online.provider == OnlineProvider::Discogs
                    && app.dialogs.online.discogs_mode == DiscogsSearchMode::ReleaseId;
                if !hide_artist {
                    ui.label(s.lbl_artist);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.online.artist_query)
                            .desired_width(250.0),
                    );
                    if r.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                        start_search = true;
                    }
                    ui.end_row();
                }
                let sec_lbl = if app.dialogs.online.provider == OnlineProvider::Discogs {
                    app.dialogs.online.discogs_mode.secondary_label()
                } else {
                    s.lbl_album_barcode
                };
                ui.label(sec_lbl);
                let r2 = ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.online.album_query)
                        .desired_width(250.0)
                        .hint_text(s.hint_album_barcode),
                );
                if r2.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                    start_search = true;
                }
                ui.end_row();
            } else if app.dialogs.online.provider == OnlineProvider::AcoustId {
                ui.label("Audio file:");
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
                ui.label(track_lbl);
                ui.end_row();
                if app.settings.acoustid_api_key.trim().is_empty() {
                    ui.label("API Key:");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.settings.acoustid_api_key)
                            .password(true)
                            .desired_width(250.0),
                    );
                    ui.end_row();
                }
            } else {
                ui.label("Local tracks:");
                let cnt = app.dialogs.online.local_track_ids.iter().flatten().count();
                ui.label(format!("{cnt} track(s) for CD TOC lookup"));
                ui.end_row();
            }
        });

    if let Some(err) = &app.dialogs.online.error {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ui.ctx()).danger));
    }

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

    ui.add_space(4.0);
    let mut fetch_selected = false;

    egui::Frame::group(ui.style()).show(ui, |ui| {
        krate_scroll_vertical(ui, "online_results_table_scroll", Some(300.0), |ui| {
            if app.dialogs.online.results.is_empty() && !app.dialogs.online.loading {
                ui.label(
                    egui::RichText::new("No results found. Click '< Back' to refine your search.")
                        .color(ui.visuals().weak_text_color()),
                );
                return;
            }
            egui::Grid::new("online_results_grid")
                .striped(true)
                .num_columns(6)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    ui.strong("Album");
                    ui.strong("Artist");
                    ui.strong("Year");
                    ui.strong("Country");
                    ui.strong("Tracks");
                    ui.strong("Label / Score");
                    ui.end_row();

                    for (idx, rel) in app.dialogs.online.results.iter().enumerate() {
                        let selected = app.dialogs.online.selected_result_idx == Some(idx);
                        let resp = ui.selectable_label(selected, &rel.title);
                        if resp.clicked() {
                            app.dialogs.online.selected_result_idx = Some(idx);
                        }
                        if resp.double_clicked() && !app.dialogs.online.loading {
                            app.dialogs.online.selected_result_idx = Some(idx);
                            fetch_selected = true;
                        }
                        ui.label(&rel.artist);
                        ui.label(&rel.date);
                        ui.label(&rel.country);
                        ui.label(rel.track_count.to_string());
                        let extra = if rel.label.is_empty() {
                            format!("{}%", rel.score)
                        } else {
                            format!("{} ({}%)", rel.label, rel.score)
                        };
                        ui.label(extra);
                        ui.end_row();
                    }
                });
        });
    });

    ui.separator();
    let can_next = !app.dialogs.online.loading
        && app
            .dialogs
            .online
            .selected_result_idx
            .is_some_and(|i| i < app.dialogs.online.results.len());

    let mut go_back = false;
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
    render_adjust_tags_view(&mut app.dialogs.online, &app.ws, s, ctx, ui);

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

    ui.horizontal(|ui| {
        ui.menu_button("Utils", |ui| {
            if ui.button("Select all metadata fields").clicked() {
                app.dialogs.online.import_fields = OnlineImportFields::default();
                app.dialogs.online.apply_cover = true;
                ui.close();
            }
            if ui.button("Unselect all metadata fields").clicked() {
                app.dialogs.online.import_fields = OnlineImportFields {
                    title: false,
                    artist: false,
                    album: false,
                    album_artist: false,
                    year: false,
                    track: false,
                    disc: false,
                    genre: false,
                    label_catno: false,
                    ids_and_isrc: false,
                    release_meta: false,
                    cover: false,
                };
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
