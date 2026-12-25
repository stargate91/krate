mod provider_options;
mod track_matcher;

use std::collections::HashMap;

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
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use provider_options::render_provider_options;
use track_matcher::{ensure_mb_cover_zoom_texture, render_release_detail_and_matcher};

pub struct OnlineSearchDialogState {
    pub provider: OnlineProvider,
    pub artist_query: String,
    pub album_query: String,
    pub loading: bool,
    pub results: Vec<MbReleaseSummary>,
    pub selected_detail: Option<MbReleaseDetail>,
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
    pub src_search_by_idx: usize,
    pub discogs_mode: DiscogsSearchMode,
    pub itunes_opts: ItunesSearchOptions,
    pub bandcamp_opts: BandcampSearchOptions,
    pub src_settings: HashMap<String, String>,
    pub last_provider: OnlineProvider,
    pub import_fields: OnlineImportFields,
    pub error: Option<String>,
    pub local_track_ids: Vec<Option<u64>>,
    pub track_offset: usize,
}

impl Default for OnlineSearchDialogState {
    fn default() -> Self {
        Self {
            provider: OnlineProvider::MusicBrainz,
            artist_query: String::new(),
            album_query: String::new(),
            loading: false,
            results: Vec::new(),
            selected_detail: None,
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
            src_search_by_idx: 0,
            discogs_mode: DiscogsSearchMode::ArtistAlbum,
            itunes_opts: ItunesSearchOptions::default(),
            bandcamp_opts: BandcampSearchOptions::default(),
            src_settings: HashMap::new(),
            last_provider: OnlineProvider::MusicBrainz,
            import_fields: OnlineImportFields::default(),
            error: None,
            local_track_ids: Vec::new(),
            track_offset: 0,
        }
    }
}

pub fn show_online_search_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_release = false;

    egui::Window::new(s.dlg_mb_title)
        .open(&mut open)
        .default_width(880.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(s.lbl_provider);
                egui::ComboBox::from_id_salt("online_provider_combo")
                    .width(210.0)
                    .selected_text(app.dialogs.online.provider.label())
                    .show_ui(ui, |ui| {
                        for prov in [
                            OnlineProvider::MusicBrainz,
                            OnlineProvider::Discogs,
                            OnlineProvider::AppleMusic,
                            OnlineProvider::Itunes,
                            OnlineProvider::Bandcamp,
                            OnlineProvider::Deezer,
                            OnlineProvider::AcoustId,
                            OnlineProvider::GnuDb,
                        ] {
                            let lbl = prov.label();
                            if ui
                                .selectable_value(&mut app.dialogs.online.provider, prov.clone(), lbl)
                                .clicked()
                            {
                                app.dialogs.online.last_provider = prov;
                            }
                        }
                        for ws in &app.definitions.web_sources {
                            if ws.name == "iTunes Store" {
                                continue;
                            }
                            let prov = OnlineProvider::WebSource(ws.name.clone());
                            let lbl = prov.label();
                            if ui
                                .selectable_value(&mut app.dialogs.online.provider, prov.clone(), lbl)
                                .clicked()
                            {
                                app.dialogs.online.last_provider = prov;
                            }
                        }
                        for ss in &app.definitions.src_scripts {
                            let prov = OnlineProvider::SrcScript(ss.name.clone());
                            let lbl = prov.label();
                            if ui
                                .selectable_value(&mut app.dialogs.online.provider, prov.clone(), lbl)
                                .clicked()
                            {
                                app.dialogs.online.last_provider = prov;
                            }
                        }
                    });
                if !matches!(
                    app.dialogs.online.provider,
                    OnlineProvider::AcoustId | OnlineProvider::GnuDb
                ) {
                    let hide_artist = app.dialogs.online.provider == OnlineProvider::Discogs
                        && app.dialogs.online.discogs_mode == DiscogsSearchMode::ReleaseId;
                    if !hide_artist {
                        ui.label(s.lbl_artist);
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.online.artist_query)
                                .desired_width(140.0),
                        );
                    }
                    let sec_lbl = if app.dialogs.online.provider == OnlineProvider::Discogs {
                        app.dialogs.online.discogs_mode.secondary_label()
                    } else {
                        s.lbl_album_barcode
                    };
                    ui.label(sec_lbl);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.online.album_query)
                            .desired_width(160.0)
                            .hint_text(s.hint_album_barcode),
                    );
                }
                ui.checkbox(&mut app.dialogs.online.fetch_cover, s.lbl_fetch_cover);
                ui.checkbox(&mut app.dialogs.online.cover_only_mode, "Cover-only");
                let search_lbl = match app.dialogs.online.provider {
                    OnlineProvider::AcoustId => "Identify (fpcalc)",
                    OnlineProvider::GnuDb => "Lookup TOC",
                    _ => s.btn_search,
                };
                if ui
                    .add_enabled(!app.dialogs.online.loading, egui::Button::new(search_lbl))
                    .clicked()
                {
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
                    app.dialogs.online.selected_detail = None;
                    app.dialogs.online.covers.clear();
                    app.dialogs.online.cover_preview_idx = 0;
                    app.dialogs.online.cover_texture = None;
                    app.dialogs.online.cover_zoom_texture = None;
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
                        src_scripts: app.definitions.src_scripts.clone(),
                        src_settings: app.dialogs.online.src_settings.clone(),
                        src_search_by_idx: app.dialogs.online.src_search_by_idx,
                    });
                }
            });

            render_provider_options(
                &mut app.dialogs.online,
                &mut app.settings,
                &mut app.definitions,
                s,
                ui,
            );

            if app.dialogs.online.loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(s.lbl_mb_loading);
                });
            }
            if let Some(err) = &app.dialogs.online.error {
                ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
            }

            ui.separator();

            ui.columns(2, |cols| {
                cols[0].strong(s.lbl_mb_results);
                egui::ScrollArea::vertical()
                    .id_salt("mb_results_scroll")
                    .max_height(300.0)
                    .show(&mut cols[0], |ui| {
                        let mut fetch_id: Option<String> = None;
                        for rel in &app.dialogs.online.results {
                            let selected = app
                                .dialogs
                                .online
                                .selected_detail
                                .as_ref()
                                .is_some_and(|d| d.id == rel.id);
                            let label = format!(
                                "[{}%] {} - {} ({} {}) [{} tracks]",
                                rel.score,
                                rel.artist,
                                rel.title,
                                rel.date,
                                rel.country,
                                rel.track_count
                            );
                            if ui.selectable_label(selected, label).clicked() {
                                fetch_id = Some(rel.id.clone());
                            }
                        }
                        if let Some(rel_id) = fetch_id {
                            app.dialogs.online.loading = true;
                            app.dialogs.online.error = None;
                            app.dialogs.online.track_offset = 0;
                            app.dialogs.online.cover_preview_idx = 0;
                            app.dialogs.online.cover_texture = None;
                            app.dialogs.online.cover_zoom_texture = None;
                            app.worker.send(WorkerCommand::FetchOnlineRelease {
                                provider: app.dialogs.online.provider.clone(),
                                id: rel_id,
                                fetch_cover: app.dialogs.online.fetch_cover,
                                mb_cover_resolution: app.dialogs.online.cover_resolution,
                                mb_fetch_all_covers: app.dialogs.online.fetch_all_covers,
                                discogs_token: app.settings.discogs_token.clone(),
                                discogs_multi_cover: app.settings.discogs_fetch_all_covers,
                                itunes_opts: app.dialogs.online.itunes_opts.clone(),
                                bandcamp_opts: app.dialogs.online.bandcamp_opts.clone(),
                                web_sources: app.definitions.web_sources.clone(),
                                src_scripts: app.definitions.src_scripts.clone(),
                                src_settings: app.dialogs.online.src_settings.clone(),
                            });
                        }
                    });

                cols[1].strong(s.lbl_mb_matching);
                render_release_detail_and_matcher(
                    &mut app.dialogs.online,
                    &app.ws,
                    s,
                    ctx,
                    &mut cols[1],
                );
            });

            ui.separator();
            let target_count = app.dialogs.online.local_track_ids.iter().flatten().count();
            let can_apply = app.dialogs.online.selected_detail.is_some() && target_count > 0;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        can_apply,
                        egui::Button::new(format!("{} ({target_count})", s.btn_apply)),
                    )
                    .clicked()
                {
                    should_apply_release = true;
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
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
        }
    }

    if should_apply_release {
        app.apply_selected_online_release();
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

