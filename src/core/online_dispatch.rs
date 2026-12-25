use std::collections::HashMap;
use std::path::PathBuf;

use crate::core::acoustid::lookup_acoustid;
use crate::core::bandcamp::{BandcampSearchOptions, fetch_bandcamp_release, search_bandcamp};
use crate::core::deezer::{fetch_deezer_release, search_deezer};
use crate::core::discogs::{
    DiscogsSearchMode, fetch_discogs_covers, fetch_discogs_release, search_discogs_with_mode,
};
use crate::core::gnudb::{fetch_gnudb_release, search_gnudb};
use crate::core::itunes::{
    ItunesSearchOptions, fetch_itunes_release_with_options, search_itunes_with_options,
};
use crate::core::model::CoverArt;
use crate::core::musicbrainz::{
    fetch_cover_art_with_options, fetch_release_detail, search_releases,
};
use crate::core::online_types::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineProvider,
};
use crate::core::src_script::{
    SrcScriptDef, fetch_src_release_with_settings, search_src_script_with_settings,
};
use crate::core::websources::{WebSourceDef, fetch_websource_release, search_websource};

pub struct OnlineSearchRequest {
    pub provider: OnlineProvider,
    pub artist: String,
    pub album: String,
    pub discogs_mode: DiscogsSearchMode,
    pub discogs_token: String,
    pub itunes_opts: ItunesSearchOptions,
    pub bandcamp_opts: BandcampSearchOptions,
    pub acoustid_api_key: String,
    pub sample_path: Option<PathBuf>,
    pub track_durations_secs: Vec<u64>,
    pub web_sources: Vec<WebSourceDef>,
    pub src_scripts: Vec<SrcScriptDef>,
    pub src_settings: HashMap<String, String>,
    pub src_search_by_idx: usize,
}

pub struct OnlineReleaseFetchRequest {
    pub provider: OnlineProvider,
    pub id: String,
    pub fetch_cover: bool,
    pub mb_cover_resolution: CoverResolution,
    pub mb_fetch_all_covers: bool,
    pub discogs_token: String,
    pub discogs_multi_cover: bool,
    pub itunes_opts: ItunesSearchOptions,
    pub bandcamp_opts: BandcampSearchOptions,
    pub web_sources: Vec<WebSourceDef>,
    pub src_scripts: Vec<SrcScriptDef>,
    pub src_settings: HashMap<String, String>,
}

pub fn format_src_search_query(
    def: &SrcScriptDef,
    artist: &str,
    album: &str,
    search_by_idx: usize,
) -> String {
    let artist_t = artist.trim();
    let album_t = album.trim();
    let combined = format!("{artist_t} {album_t}").trim().to_string();
    if let Some((_, tpl)) = def.search_by.get(search_by_idx) {
        tpl.replace("%artist%", artist_t)
            .replace("%album%", album_t)
            .replace("%s", &combined)
    } else {
        combined
    }
}

pub fn execute_online_search(req: &OnlineSearchRequest) -> Result<Vec<MbReleaseSummary>, String> {
    match &req.provider {
        OnlineProvider::MusicBrainz => search_releases(&req.artist, &req.album),
        OnlineProvider::Discogs => search_discogs_with_mode(
            &req.artist,
            &req.album,
            req.discogs_mode,
            &req.discogs_token,
        ),
        OnlineProvider::AppleMusic => search_itunes_with_options(
            &req.artist,
            &req.album,
            &ItunesSearchOptions {
                apple_music_mode: true,
                ..req.itunes_opts.clone()
            },
        ),
        OnlineProvider::Itunes => {
            search_itunes_with_options(&req.artist, &req.album, &req.itunes_opts)
        }
        OnlineProvider::Deezer => search_deezer(&req.artist, &req.album),
        OnlineProvider::Bandcamp => {
            search_bandcamp(&req.artist, &req.album, &req.bandcamp_opts)
        }
        OnlineProvider::AcoustId => match &req.sample_path {
            Some(p) => lookup_acoustid(p, &req.acoustid_api_key),
            None => Err("No local track selected for AcoustID fingerprint.".to_string()),
        },
        OnlineProvider::GnuDb => search_gnudb(&req.track_durations_secs),
        OnlineProvider::WebSource(name) => {
            if let Some(def) = req.web_sources.iter().find(|w| &w.name == name) {
                search_websource(def, &req.artist, &req.album)
            } else {
                Err(format!("Web source '{name}' not found."))
            }
        }
        OnlineProvider::SrcScript(name) => {
            if let Some(def) = req.src_scripts.iter().find(|s| &s.name == name) {
                let q = format_src_search_query(
                    def,
                    &req.artist,
                    &req.album,
                    req.src_search_by_idx,
                );
                search_src_script_with_settings(def, &q, &req.src_settings)
            } else {
                Err(format!(".src script '{name}' not found."))
            }
        }
    }
}

pub type OnlineReleaseFetchResult = (
    Result<MbReleaseDetail, String>,
    Option<Result<Vec<CoverArt>, String>>,
);

pub fn execute_online_release_fetch(
    req: &OnlineReleaseFetchRequest,
) -> OnlineReleaseFetchResult {
    match &req.provider {
        OnlineProvider::MusicBrainz | OnlineProvider::AcoustId => {
            let d = fetch_release_detail(&req.id);
            let c = if req.fetch_cover && d.is_ok() {
                Some(fetch_cover_art_with_options(
                    &req.id,
                    req.mb_cover_resolution,
                    req.mb_fetch_all_covers,
                ))
            } else {
                None
            };
            (d, c)
        }
        OnlineProvider::Discogs => {
            let d = fetch_discogs_release(&req.id, &req.discogs_token);
            let max_imgs = if req.discogs_multi_cover { 5 } else { 1 };
            let c = if req.fetch_cover && d.is_ok() {
                Some(fetch_discogs_covers(&req.id, &req.discogs_token, max_imgs))
            } else {
                None
            };
            (d, c)
        }
        OnlineProvider::AppleMusic => {
            let (d, c_opt) = fetch_itunes_release_with_options(
                &req.id,
                req.fetch_cover,
                &ItunesSearchOptions {
                    apple_music_mode: true,
                    ..req.itunes_opts.clone()
                },
            );
            (d, c_opt.map(|r| r.map(|art| vec![art])))
        }
        OnlineProvider::Itunes => {
            let (d, c_opt) = fetch_itunes_release_with_options(
                &req.id,
                req.fetch_cover,
                &req.itunes_opts,
            );
            (d, c_opt.map(|r| r.map(|art| vec![art])))
        }
        OnlineProvider::Deezer => {
            let (d, c_opt) = fetch_deezer_release(&req.id, req.fetch_cover);
            (d, c_opt.map(|r| r.map(|art| vec![art])))
        }
        OnlineProvider::Bandcamp => {
            let (d, c_opt) =
                fetch_bandcamp_release(&req.id, req.fetch_cover, &req.bandcamp_opts);
            (d, c_opt.map(|r| r.map(|art| vec![art])))
        }
        OnlineProvider::GnuDb => (fetch_gnudb_release(&req.id), None),
        OnlineProvider::WebSource(name) => {
            if let Some(def) = req.web_sources.iter().find(|w| &w.name == name) {
                let (d, c_opt) = fetch_websource_release(def, &req.id, req.fetch_cover);
                (d, c_opt.map(|r| r.map(|art| vec![art])))
            } else {
                (Err(format!("Web source '{name}' not found.")), None)
            }
        }
        OnlineProvider::SrcScript(name) => {
            if let Some(def) = req.src_scripts.iter().find(|s| &s.name == name) {
                let (d, c_opt) = fetch_src_release_with_settings(
                    def,
                    &req.id,
                    req.fetch_cover,
                    &req.src_settings,
                );
                (d, c_opt.map(|r| r.map(|art| vec![art])))
            } else {
                (Err(format!(".src script '{name}' not found.")), None)
            }
        }
    }
}

