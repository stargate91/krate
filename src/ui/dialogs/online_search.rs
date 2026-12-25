use std::collections::HashMap;

use eframe::egui;

use crate::core::bandcamp::{BandcampDateFormat, BandcampSearchOptions};
use crate::core::discogs::DiscogsSearchMode;
use crate::core::i18n::Strings;
use crate::core::itunes::{ITUNES_COUNTRIES, ItunesSearchOptions};
use crate::core::model::CoverArt;
use crate::core::musicbrainz::{auto_align_by_duration, auto_align_by_title};
pub use crate::core::online_types::OnlineImportFields;
use crate::core::online_types::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineProvider,
    apply_online_release_to_tracks,
};
use crate::core::src_script::load_src_scripts;
use crate::core::websources::{default_websources_dir, load_web_sources};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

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

fn ensure_mb_cover_texture(
    app: &mut KrateApp,
    ctx: &egui::Context,
    art: &CoverArt,
    mbid: &str,
) -> Option<egui::TextureId> {
    if let Some((cached_id, tex)) = &app.dialogs.online.cover_texture
        && cached_id == mbid
    {
        return Some(tex.id());
    }
    let img = image::load_from_memory(&art.data).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, &img.into_raw());
    let tex = ctx.load_texture(
        format!("mb_cover_{mbid}"),
        color_img,
        egui::TextureOptions::LINEAR,
    );
    let id = tex.id();
    app.dialogs.online.cover_texture = Some((mbid.to_string(), tex));
    Some(id)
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
                        .online.local_track_ids
                        .iter()
                        .flatten()
                        .next()
                        .and_then(|id| app.track_index_by_id.get(id).map(|&i| app.tracks[i].path.clone()));
                    let track_durations_secs: Vec<u64> = app
                        .dialogs
                        .online.local_track_ids
                        .iter()
                        .flatten()
                        .filter_map(|id| {
                            app.track_index_by_id
                                .get(id)
                                .map(|&i| app.tracks[i].properties.duration_secs)
                        })
                        .collect();
                    let mut artist_q = app.dialogs.online.artist_query.clone();
                    let mut album_q = app.dialogs.online.album_query.clone();
                    if let OnlineProvider::SrcScript(ref sname) = app.dialogs.online.provider
                        && let Some(def) = app.dialogs.src_scripts.iter().find(|d| &d.name == sname)
                        && let Some((_, tpl)) = def.search_by.get(app.dialogs.online.src_search_by_idx)
                    {
                        let combined = format!("{} {}", artist_q.trim(), album_q.trim())
                            .trim()
                            .to_string();
                        album_q = tpl
                            .replace("%artist%", artist_q.trim())
                            .replace("%album%", album_q.trim())
                            .replace("%s", &combined);
                        artist_q.clear();
                    }
                    app.dialogs.online.last_provider = app.dialogs.online.provider.clone();
                    app.dialogs.online.loading = true;
                    app.dialogs.online.error = None;
                    app.dialogs.online.selected_detail = None;
                    app.dialogs.online.covers.clear();
                    app.dialogs.online.cover_preview_idx = 0;
                    app.dialogs.online.cover_texture = None;
                    app.worker.send(WorkerCommand::SearchOnline {
                        provider: app.dialogs.online.provider.clone(),
                        artist: artist_q,
                        album: album_q,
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
                    });
                }
            });
            render_provider_options(app, s, ui);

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
                                .online.selected_detail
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
                if let Some(detail) = app.dialogs.online.selected_detail.clone() {
                    let covers_clone = app.dialogs.online.covers.clone();
                    if app.dialogs.online.cover_preview_idx >= covers_clone.len() {
                        app.dialogs.online.cover_preview_idx = 0;
                    }
                    let cov_idx = app.dialogs.online.cover_preview_idx;
                    let active_cover = covers_clone.get(cov_idx).cloned();
                    cols[1].horizontal(|ui| {
                        let tex_id_key = format!("{}_{cov_idx}", detail.id);
                        if let Some(art) = &active_cover
                            && let Some(tex_id) = ensure_mb_cover_texture(app, ctx, art, &tex_id_key)
                        {
                            let img_resp = ui
                                .add(
                                    egui::Image::new((tex_id, egui::vec2(72.0, 72.0)))
                                        .sense(egui::Sense::click()),
                                )
                                .on_hover_text("Click to zoom cover preview");
                            if img_resp.clicked() {
                                app.dialogs.online.cover_zoom_open = true;
                            }
                        }
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} - {} ({})",
                                    detail.artist, detail.title, detail.year
                                ))
                                .strong(),
                            );
                            if !detail.label.is_empty()
                                || !detail.genre.is_empty()
                                || !detail.release_type.is_empty()
                            {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} {} {}",
                                        detail.label, detail.genre, detail.release_type
                                    ))
                                    .small()
                                    .color(ui.visuals().weak_text_color()),
                                );
                            }
                            if let Some(art) = &active_cover {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Cover {}/{}: {} ({}x{} px, {} KB)",
                                            cov_idx + 1,
                                            covers_clone.len(),
                                            art.pic_type.label(),
                                            art.width.unwrap_or(0),
                                            art.height.unwrap_or(0),
                                            art.size_kb()
                                        ))
                                        .small(),
                                    );
                                    if covers_clone.len() > 1 {
                                        if ui.small_button("<").clicked() {
                                            app.dialogs.online.cover_preview_idx = if cov_idx == 0 {
                                                covers_clone.len() - 1
                                            } else {
                                                cov_idx - 1
                                            };
                                        }
                                        if ui.small_button(">").clicked() {
                                            app.dialogs.online.cover_preview_idx =
                                                (cov_idx + 1) % covers_clone.len();
                                        }
                                    }
                                });
                                ui.checkbox(&mut app.dialogs.online.apply_cover, s.lbl_mb_embed_cover);
                            } else if app.dialogs.online.fetch_cover {
                                ui.label(
                                    egui::RichText::new(s.lbl_mb_no_cover)
                                        .small()
                                        .color(ui.visuals().weak_text_color()),
                                );
                            }
                        });
                    });

                    if app.dialogs.online.cover_only_mode {
                        cols[1].label(
                            egui::RichText::new(
                                "Cover-only mode active: existing tag fields will not be modified.",
                            )
                            .small()
                            .color(egui::Color32::from_rgb(100, 180, 235)),
                        );
                    } else {
                    cols[1].horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(s.lbl_import_fields).small());
                        ui.checkbox(&mut app.dialogs.online.import_fields.title, s.field_title);
                        ui.checkbox(&mut app.dialogs.online.import_fields.artist, s.field_artist);
                        ui.checkbox(&mut app.dialogs.online.import_fields.album, s.field_album);
                        ui.checkbox(
                            &mut app.dialogs.online.import_fields.album_artist,
                            s.field_album_artist,
                        );
                        ui.checkbox(&mut app.dialogs.online.import_fields.year, s.field_year);
                        ui.checkbox(&mut app.dialogs.online.import_fields.track, s.field_track);
                        ui.checkbox(&mut app.dialogs.online.import_fields.disc, s.field_disc);
                        ui.checkbox(&mut app.dialogs.online.import_fields.genre, s.field_genre);
                        ui.checkbox(
                            &mut app.dialogs.online.import_fields.label_catno,
                            "Label/Cat#",
                        );
                        ui.checkbox(
                            &mut app.dialogs.online.import_fields.ids_and_isrc,
                            "MBIDs/ISRC",
                        );
                        ui.checkbox(
                            &mut app.dialogs.online.import_fields.release_meta,
                            "Barcode/Country/Type",
                        );
                    });
                    }

                    let max_offset = detail.tracks.len().saturating_sub(1);
                    cols[1].horizontal_wrapped(|ui| {
                        ui.label(s.lbl_mb_offset);
                        ui.add(
                            egui::DragValue::new(&mut app.dialogs.online.track_offset)
                                .range(0..=max_offset),
                        );
                        if ui
                            .button(s.btn_mb_auto_align)
                            .on_hover_text(s.tip_mb_auto_align)
                            .clicked()
                        {
                            let local_refs: Vec<&crate::core::model::Track> = app
                                .dialogs
                                .online.local_track_ids
                                .iter()
                                .flatten()
                                .filter_map(|id| {
                                    app.track_index_by_id.get(id).map(|&i| &app.tracks[i])
                                })
                                .collect();
                            let slice = detail
                                .tracks
                                .get(app.dialogs.online.track_offset..)
                                .unwrap_or(&detail.tracks);
                            app.dialogs.online.local_track_ids =
                                auto_align_by_duration(&local_refs, slice)
                                    .into_iter()
                                    .map(Some)
                                    .collect();
                        }
                        if ui
                            .button("Auto-align by Title")
                            .on_hover_text("Sort local tracks to match release titles via edit distance")
                            .clicked()
                        {
                            let local_refs: Vec<&crate::core::model::Track> = app
                                .dialogs
                                .online.local_track_ids
                                .iter()
                                .flatten()
                                .filter_map(|id| {
                                    app.track_index_by_id.get(id).map(|&i| &app.tracks[i])
                                })
                                .collect();
                            let slice = detail
                                .tracks
                                .get(app.dialogs.online.track_offset..)
                                .unwrap_or(&detail.tracks);
                            app.dialogs.online.local_track_ids =
                                auto_align_by_title(&local_refs, slice)
                                    .into_iter()
                                    .map(Some)
                                    .collect();
                        }
                    });

                    cols[1].separator();
                    let local_len = app.dialogs.online.local_track_ids.len();
                    let mut swap_pair: Option<(usize, usize)> = None;
                    let mut server_swap: Option<(usize, usize)> = None;
                    let mut insert_gap_at: Option<usize> = None;
                    let mut remove_gap_at: Option<usize> = None;

                    egui::ScrollArea::vertical()
                        .id_salt("mb_tracks_scroll")
                        .max_height(190.0)
                        .show(&mut cols[1], |ui| {
                            for pos in 0..local_len {
                                let local_opt = app.dialogs.online.local_track_ids[pos];
                                let local_track = local_opt.and_then(|local_id| {
                                    app.track_index_by_id
                                        .get(&local_id)
                                        .map(|&idx| &app.tracks[idx])
                                });
                                let local_name = local_track
                                    .map(|t| t.file_name.as_str())
                                    .unwrap_or("— (skip / gap) —");
                                let mb_idx = pos + app.dialogs.online.track_offset;
                                let mb_tr_opt = detail.tracks.get(mb_idx);
                                let mb_label = mb_tr_opt
                                    .map(|tr| format!("{}.{:02} {}", tr.disc, tr.position, tr.title))
                                    .unwrap_or_else(|| s.lbl_mb_unmatched_track.to_string());

                                ui.horizontal(|ui| {
                                    if small_icon_button(ui, IconKind::ArrowUp, pos > 0).clicked() {
                                        swap_pair = Some((pos, pos - 1));
                                    }
                                    if small_icon_button(
                                        ui,
                                        IconKind::ArrowDown,
                                        pos + 1 < local_len,
                                    )
                                    .clicked()
                                    {
                                        swap_pair = Some((pos, pos + 1));
                                    }
                                    if local_opt.is_none() {
                                        if ui.small_button("-Gap").clicked() {
                                            remove_gap_at = Some(pos);
                                        }
                                    } else if ui.small_button("+Gap").on_hover_text("Insert missing track gap here").clicked() {
                                        insert_gap_at = Some(pos);
                                    }
                                    let row_lbl = ui.label(format!("{local_name}  ->  {mb_label}"));
                                    if let (Some(lt), Some(rt)) = (local_track, mb_tr_opt) {
                                        row_lbl.on_hover_text(format!(
                                            "Title: \"{}\" -> \"{}\"\nArtist: \"{}\" -> \"{}\"\nTrack: \"{}\" -> \"{:02}\"",
                                            lt.current_tags.title,
                                            rt.title,
                                            lt.current_tags.artist,
                                            rt.artist,
                                            lt.current_tags.track,
                                            rt.position
                                        ));
                                    }
                                    if mb_idx < detail.tracks.len() {
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui
                                                .add_enabled(
                                                    mb_idx + 1 < detail.tracks.len(),
                                                    egui::Button::new("v").small(),
                                                )
                                                .on_hover_text("Move server track down")
                                                .clicked()
                                            {
                                                server_swap = Some((mb_idx, mb_idx + 1));
                                            }
                                            if ui
                                                .add_enabled(mb_idx > 0, egui::Button::new("^").small())
                                                .on_hover_text("Move server track up")
                                                .clicked()
                                            {
                                                server_swap = Some((mb_idx, mb_idx - 1));
                                            }
                                        });
                                    }
                                });
                            }
                        });

                    if let Some((a, b)) = swap_pair {
                        app.dialogs.online.local_track_ids.swap(a, b);
                    }
                    if let Some((a, b)) = server_swap
                        && let Some(ref mut det) = app.dialogs.online.selected_detail
                        && a < det.tracks.len()
                        && b < det.tracks.len()
                    {
                        det.tracks.swap(a, b);
                    }
                    if let Some(pos) = insert_gap_at {
                        app.dialogs.online.local_track_ids.insert(pos, None);
                    }
                    if let Some(pos) = remove_gap_at {
                        app.dialogs.online.local_track_ids.remove(pos);
                    }
                } else {
                    cols[1].label(s.lbl_mb_select_release);
                }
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
            .online.covers
            .get(app.dialogs.online.cover_preview_idx)
            .cloned()
        && let Some(detail) = &app.dialogs.online.selected_detail
    {
        let mut zoom_open = true;
        let tex_key = format!("{}_{}", detail.id, app.dialogs.online.cover_preview_idx);
        if let Some(tex_id) = ensure_mb_cover_texture(app, ctx, &art, &tex_key) {
            egui::Window::new("Cover Art Preview")
                .open(&mut zoom_open)
                .collapsible(false)
                .resizable(true)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    let w = art.width.unwrap_or(500) as f32;
                    let h = art.height.unwrap_or(500) as f32;
                    let max_side = 520.0;
                    let scale = (max_side / w.max(h)).min(1.0);
                    ui.image((tex_id, egui::vec2(w * scale, h * scale)));
                    ui.label(format!(
                        "{} | {}x{} px | {} KB | {}",
                        art.pic_type.label(),
                        art.width.unwrap_or(0),
                        art.height.unwrap_or(0),
                        art.size_kb(),
                        art.mime_type
                    ));
                });
        }
        if !zoom_open {
            app.dialogs.online.cover_zoom_open = false;
        }
    }

    if should_apply_release {
        if let Some(detail) = app.dialogs.online.selected_detail.clone() {
            let slot_ids = app.dialogs.online.local_track_ids.clone();
            let target_ids: Vec<u64> = slot_ids.iter().flatten().copied().collect();
            let before = app.capture_snapshots(&target_ids);
            let offset = app.dialogs.online.track_offset;
            let apply_cover = app.dialogs.online.apply_cover && app.dialogs.online.import_fields.cover;
            let fields = app.dialogs.online.import_fields.clone();
            let covers_opt = app.dialogs.online.covers.clone();
            let cover_only_mode = app.dialogs.online.cover_only_mode;
            let updated = apply_online_release_to_tracks(
                &mut app.tracks,
                &app.track_index_by_id,
                &slot_ids,
                &detail,
                &covers_opt,
                offset,
                &fields,
                apply_cover,
                cover_only_mode,
            );
            app.push_tag_history(s.hist_online_tag, before, None);
            app.cover_texture = None;
            app.editor_sync_needed = true;
            app.view_dirty = true;
            app.sort_needed = true;
            app.status_message =
                format!("Applied online metadata to {updated} track(s) (Ctrl+S to save).");
            app.maybe_auto_save();
        }
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn render_provider_options(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    match &app.dialogs.online.provider {
        OnlineProvider::MusicBrainz => {
            ui.horizontal(|ui| {
                ui.label("Cover Art Archive size:");
                egui::ComboBox::from_id_salt("mb_cover_res_combo")
                    .width(95.0)
                    .selected_text(app.dialogs.online.cover_resolution.label())
                    .show_ui(ui, |ui| {
                        for r in [
                            CoverResolution::Thumb250,
                            CoverResolution::Medium500,
                            CoverResolution::Large1200,
                            CoverResolution::Original,
                        ] {
                            ui.selectable_value(
                                &mut app.dialogs.online.cover_resolution,
                                r,
                                r.label(),
                            );
                        }
                    });
                ui.checkbox(
                    &mut app.dialogs.online.fetch_all_covers,
                    "Fetch all cover types (Front/Back/Media)",
                );
            });
        }
        OnlineProvider::Discogs => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Search mode:");
                egui::ComboBox::from_id_salt("discogs_mode_combo")
                    .width(120.0)
                    .selected_text(app.dialogs.online.discogs_mode.label())
                    .show_ui(ui, |ui| {
                        for m in DiscogsSearchMode::ALL {
                            ui.selectable_value(
                                &mut app.dialogs.online.discogs_mode,
                                m,
                                m.label(),
                            );
                        }
                    });
                ui.label(s.lbl_discogs_token);
                ui.add(
                    egui::TextEdit::singleline(&mut app.settings.discogs_token)
                        .password(true)
                        .desired_width(180.0),
                );
                ui.checkbox(
                    &mut app.settings.discogs_fetch_all_covers,
                    "Fetch multiple images (up to 5)",
                );
            });
        }
        OnlineProvider::AppleMusic | OnlineProvider::Itunes => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Country / Storefront:");
                let cur_cc = app.dialogs.online.itunes_opts.country.to_ascii_lowercase();
                let cur_lbl = ITUNES_COUNTRIES
                    .iter()
                    .find(|(code, _)| *code == cur_cc)
                    .map(|(_, lbl)| *lbl)
                    .unwrap_or(cur_cc.as_str());
                egui::ComboBox::from_id_salt("itunes_country_combo")
                    .width(170.0)
                    .selected_text(cur_lbl)
                    .show_ui(ui, |ui| {
                        for &(code, lbl) in ITUNES_COUNTRIES {
                            ui.selectable_value(
                                &mut app.dialogs.online.itunes_opts.country,
                                code.to_string(),
                                lbl,
                            );
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.online.itunes_opts.country)
                        .desired_width(40.0),
                );
                ui.label("Cover size:");
                egui::ComboBox::from_id_salt("itunes_cover_sz_combo")
                    .width(100.0)
                    .selected_text(format!("{} px", app.dialogs.online.itunes_opts.cover_size))
                    .show_ui(ui, |ui| {
                        for sz in [600u32, 1200, 3000] {
                            ui.selectable_value(
                                &mut app.dialogs.online.itunes_opts.cover_size,
                                sz,
                                format!("{sz} px"),
                            );
                        }
                    });
            });
        }
        OnlineProvider::Bandcamp => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Year format:");
                egui::ComboBox::from_id_salt("bandcamp_date_fmt")
                    .width(110.0)
                    .selected_text(app.dialogs.online.bandcamp_opts.date_format.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut app.dialogs.online.bandcamp_opts.date_format,
                            BandcampDateFormat::YearOnly,
                            BandcampDateFormat::YearOnly.label(),
                        );
                        ui.selectable_value(
                            &mut app.dialogs.online.bandcamp_opts.date_format,
                            BandcampDateFormat::FullDate,
                            BandcampDateFormat::FullDate.label(),
                        );
                    });
                ui.checkbox(
                    &mut app.dialogs.online.bandcamp_opts.highest_quality_cover,
                    "Highest quality cover art (_0)",
                );
                ui.checkbox(
                    &mut app.dialogs.online.bandcamp_opts.include_tracks,
                    "Results include albums / tracks",
                );
            });
        }
        OnlineProvider::Deezer => {
            ui.label(
                egui::RichText::new("Searches Deezer albums via api.deezer.com (includes UPC, ISRC, and 1000px cover art).")
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
        }
        OnlineProvider::AcoustId => {
            ui.horizontal(|ui| {
                ui.label("AcoustID API Key:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.settings.acoustid_api_key)
                        .password(true)
                        .desired_width(220.0),
                );
                ui.label(
                    egui::RichText::new("Uses local 'fpcalc' CLI on the first track and matches against MusicBrainz.")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            });
        }
        OnlineProvider::WebSource(_) | OnlineProvider::SrcScript(_) => {
            ui.horizontal_wrapped(|ui| {
                if let OnlineProvider::SrcScript(ref sname) = app.dialogs.online.provider
                    && let Some(def) = app.dialogs.src_scripts.iter().find(|d| &d.name == sname)
                {
                    if !def.search_by.is_empty() {
                        if app.dialogs.online.src_search_by_idx >= def.search_by.len() {
                            app.dialogs.online.src_search_by_idx = 0;
                        }
                        let sel_lbl = def.search_by[app.dialogs.online.src_search_by_idx]
                            .0
                            .as_str();
                        ui.label("Search by:");
                        egui::ComboBox::from_id_salt("src_search_by_combo")
                            .width(130.0)
                            .selected_text(sel_lbl)
                            .show_ui(ui, |ui| {
                                for (idx, (lbl, _)) in def.search_by.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut app.dialogs.online.src_search_by_idx,
                                        idx,
                                        lbl,
                                    );
                                }
                            });
                    }
                    if !def.settings_defs.is_empty() {
                        let defs = def.settings_defs.clone();
                        for (k, _lbl, default_val) in defs {
                            let entry = app
                                .dialogs
                                .online
                                .src_settings
                                .entry(k.clone())
                                .or_insert_with(|| default_val.clone());
                            ui.label(format!("{k}:"));
                            ui.add(egui::TextEdit::singleline(entry).desired_width(90.0));
                        }
                    }
                }
                if ui.small_button("Reload Web Sources").clicked() {
                    app.dialogs.web_sources = load_web_sources(None);
                    app.dialogs.src_scripts = load_src_scripts(&default_websources_dir());
                }
                if ui.small_button("Open Folder").clicked() {
                    let dir = default_websources_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = open::that(&dir);
                }
                ui.label(
                    egui::RichText::new("Drop .json or Mp3tag .src Web Source files in the folder.")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            });
        }
        _ => {}
    }
}

impl KrateApp {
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
