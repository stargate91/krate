mod provider_options;
mod track_matcher;

use std::collections::HashMap;

use eframe::egui;

use crate::core::bandcamp::BandcampSearchOptions;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::itunes::ItunesSearchOptions;
use crate::core::model::CoverArt;
use crate::core::online_match::apply_online_release_to_tracks;
pub use crate::core::online_types::OnlineImportFields;
use crate::core::online_types::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineProvider,
};
use crate::core::src_script::load_src_scripts;
use crate::core::websources::{default_websources_dir, load_web_sources};
use crate::ui::cover_preview::show_cover_lightbox_window;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

use provider_options::render_provider_options;
use track_matcher::{ensure_mb_cover_texture, render_release_detail_and_matcher};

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
                        for ws in &app.dialogs.web_sources {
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
                        for ss in &app.dialogs.src_scripts {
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
                        .and_then(|id| app.track_index_by_id.get(id).map(|&i| app.tracks[i].path.clone()));
                    let track_durations_secs: Vec<u64> = app
                        .dialogs
                        .online
                        .local_track_ids
                        .iter()
                        .flatten()
                        .filter_map(|id| {
                            app.track_index_by_id
                                .get(id)
                                .map(|&i| app.tracks[i].properties.duration_secs)
                        })
                        .collect();
                    app.dialogs.online.last_provider = app.dialogs.online.provider.clone();
                    app.dialogs.online.loading = true;
                    app.dialogs.online.error = None;
                    app.dialogs.online.selected_detail = None;
                    app.dialogs.online.covers.clear();
                    app.dialogs.online.cover_preview_idx = 0;
                    app.dialogs.online.cover_texture = None;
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
                        web_sources: app.dialogs.web_sources.clone(),
                        src_scripts: app.dialogs.src_scripts.clone(),
                        src_settings: app.dialogs.online.src_settings.clone(),
                        src_search_by_idx: app.dialogs.online.src_search_by_idx,
                    });
                }
            });

            render_provider_options(
                &mut app.dialogs.online,
                &mut app.settings,
                &mut app.dialogs.web_sources,
                &mut app.dialogs.src_scripts,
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
                                web_sources: app.dialogs.web_sources.clone(),
                                src_scripts: app.dialogs.src_scripts.clone(),
                                src_settings: app.dialogs.online.src_settings.clone(),
                            });
                        }
                    });

                cols[1].strong(s.lbl_mb_matching);
                render_release_detail_and_matcher(
                    &mut app.dialogs.online,
                    &app.tracks,
                    &app.track_index_by_id,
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
        if let Some(tex_id) = ensure_mb_cover_texture(&mut app.dialogs.online, ctx, &art, &tex_key)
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

impl KrateApp {
    fn apply_selected_online_release(&mut self) {
        let s = self.strings();
        if let Some(detail) = self.dialogs.online.selected_detail.clone() {
            let slot_ids = self.dialogs.online.local_track_ids.clone();
            let target_ids: Vec<u64> = slot_ids.iter().flatten().copied().collect();
            let before = self.capture_snapshots(&target_ids);
            let offset = self.dialogs.online.track_offset;
            let apply_cover =
                self.dialogs.online.apply_cover && self.dialogs.online.import_fields.cover;
            let fields = self.dialogs.online.import_fields.clone();
            let covers_opt = self.dialogs.online.covers.clone();
            let cover_only_mode = self.dialogs.online.cover_only_mode;
            let updated = apply_online_release_to_tracks(
                &mut self.tracks,
                &self.track_index_by_id,
                &slot_ids,
                &detail,
                &covers_opt,
                offset,
                &fields,
                apply_cover,
                cover_only_mode,
            );
            self.push_tag_history(s.hist_online_tag, before, None);
            self.cover_texture = None;
            self.editor_sync_needed = true;
            self.view_dirty = true;
            self.sort_needed = true;
            self.status_message =
                format!("Applied online metadata to {updated} track(s) (Ctrl+S to save).");
            self.maybe_auto_save();
        }
    }

    pub fn open_musicbrainz_dialog(&mut self) {
        self.dialogs.online.provider = self.dialogs.online.last_provider.clone();
        self.open_musicbrainz_dialog_mode(false);
    }

    pub fn open_online_cover_search(&mut self) {
        self.open_musicbrainz_dialog_mode(true);
    }

    pub fn open_tag_source(
        &mut self,
        provider: OnlineProvider,
        discogs_mode: Option<DiscogsSearchMode>,
    ) {
        self.dialogs.online.provider = provider.clone();
        self.dialogs.online.last_provider = provider;
        if let Some(m) = discogs_mode {
            self.dialogs.online.discogs_mode = m;
        }
        self.open_musicbrainz_dialog_mode(false);
    }

    fn open_musicbrainz_dialog_mode(&mut self, cover_only: bool) {
        let targets = self.target_tracks_for_tool();
        let ids: Vec<Option<u64>> = targets.iter().map(|t| Some(t.id)).collect();
        let initial = targets.first().map(|first| {
            let secondary = if self.dialogs.online.provider == OnlineProvider::Discogs {
                match self.dialogs.online.discogs_mode {
                    DiscogsSearchMode::ArtistAlbum => first.current_tags.album.clone(),
                    DiscogsSearchMode::ArtistTitle => first.current_tags.title.clone(),
                    DiscogsSearchMode::ArtistYear => first.current_tags.year.clone(),
                    DiscogsSearchMode::ReleaseId => String::new(),
                }
            } else {
                first.current_tags.album.clone()
            };
            (first.current_tags.artist.clone(), secondary)
        });
        if let Some((artist, album)) = initial {
            self.dialogs.online.artist_query = artist;
            self.dialogs.online.album_query = album;
        }
        self.dialogs.online.local_track_ids = ids;
        self.dialogs.online.track_offset = 0;
        self.dialogs.online.cover_preview_idx = 0;
        self.dialogs.online.cover_only_mode = cover_only;
        self.dialogs.online.cover_zoom_open = false;
        if cover_only {
            self.dialogs.online.fetch_cover = true;
            self.dialogs.online.apply_cover = true;
        }
        self.dialogs.online.error = None;
        self.dialogs.web_sources = load_web_sources(None);
        self.dialogs.src_scripts = load_src_scripts(&default_websources_dir());
        self.dialogs.active = ActiveDialog::MusicBrainz;
    }
}

