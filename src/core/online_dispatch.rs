use std::path::PathBuf;

use crate::core::acoustid::{lookup_acoustid, lookup_acoustid_by_fingerprint, run_fpcalc};
use crate::core::bandcamp::{BandcampSearchOptions, fetch_bandcamp_release, search_bandcamp};
use crate::core::cover_art_archive::fetch_cover_art_with_options;
use crate::core::deezer::{fetch_deezer_release, search_deezer};
use crate::core::discogs::{
    DiscogsSearchMode, fetch_discogs_release_and_covers, search_discogs_with_mode,
};
use crate::core::gnudb::{fetch_gnudb_release, search_gnudb};
use crate::core::itunes::{
    ItunesSearchOptions, fetch_itunes_release_with_options, search_itunes_with_options,
};
use crate::core::library_db::LibraryDb;
use crate::core::model::CoverArt;
use crate::core::musicbrainz::{fetch_release_detail, search_releases};
use crate::core::online_types::{
    CoverResolution, MbReleaseDetail, MbReleaseSummary, OnlineProvider,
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
}

pub fn execute_online_search(req: &OnlineSearchRequest) -> Result<Vec<MbReleaseSummary>, String> {
    execute_online_search_cached(req, None)
}

fn build_search_cache_key(req: &OnlineSearchRequest, acoustid_fp: Option<(u64, &str)>) -> Option<String> {
    let prov = req.provider.label();
    let artist = req.artist.trim().to_ascii_lowercase();
    let album = req.album.trim().to_ascii_lowercase();
    match &req.provider {
        OnlineProvider::AcoustId => {
            let (dur, fp) = acoustid_fp?;
            Some(format!("search|AcoustId|{dur}|{fp}"))
        }
        OnlineProvider::GnuDb => {
            let durs: Vec<String> = req.track_durations_secs.iter().map(|d| d.to_string()).collect();
            Some(format!("search|GnuDb|{}", durs.join(",")))
        }
        OnlineProvider::Discogs => Some(format!(
            "search|Discogs|{:?}|{artist}|{album}",
            req.discogs_mode
        )),
        OnlineProvider::AppleMusic | OnlineProvider::Itunes => Some(format!(
            "search|{prov}|{}:{}|{artist}|{album}",
            req.itunes_opts.country, req.itunes_opts.cover_size
        )),
        OnlineProvider::Bandcamp => Some(format!(
            "search|Bandcamp|{artist}|{album}"
        )),
        _ => Some(format!("search|{prov}|{artist}|{album}")),
    }
}

fn build_release_cache_key(req: &OnlineReleaseFetchRequest) -> String {
    let prov = req.provider.label();
    let id = req.id.trim();
    match &req.provider {
        OnlineProvider::MusicBrainz | OnlineProvider::AcoustId => format!(
            "release|{prov}|{id}|cov={}|res={:?}|all={}",
            req.fetch_cover, req.mb_cover_resolution, req.mb_fetch_all_covers
        ),
        OnlineProvider::Discogs => format!(
            "release|Discogs|{id}|cov={}|multi={}",
            req.fetch_cover, req.discogs_multi_cover
        ),
        OnlineProvider::AppleMusic | OnlineProvider::Itunes => format!(
            "release|{prov}|{id}|cov={}|c={}|sz={}",
            req.fetch_cover, req.itunes_opts.country, req.itunes_opts.cover_size
        ),
        OnlineProvider::Bandcamp => format!(
            "release|Bandcamp|{id}|cov={}|df={:?}|hq={}|tr={}",
            req.fetch_cover,
            req.bandcamp_opts.date_format,
            req.bandcamp_opts.highest_quality_cover,
            req.bandcamp_opts.include_tracks
        ),
        _ => format!("release|{prov}|{id}|cov={}", req.fetch_cover),
    }
}

pub fn execute_online_search_cached(
    req: &OnlineSearchRequest,
    db: Option<&mut LibraryDb>,
) -> Result<Vec<MbReleaseSummary>, String> {
    if req.provider == OnlineProvider::AcoustId {
        let Some(sample_path) = &req.sample_path else {
            return Err("No local track selected for AcoustID fingerprint.".to_string());
        };
        let (duration_secs, fingerprint) = if let Some(ref db_ref) = db
            && let Some(cached) = db_ref.get_fingerprint(sample_path)
        {
            cached
        } else {
            let (dur, fp) = run_fpcalc(sample_path)?;
            if let Some(ref db_ref) = db
                && let Err(e) = db_ref.upsert_fingerprint(sample_path, dur, &fp)
            {
                tracing::warn!(error = %e, "Failed caching audio fingerprint");
            }
            (dur, fp)
        };
        if let Some(key) = build_search_cache_key(req, Some((duration_secs, &fingerprint)))
            && let Some(ref db_ref) = db
            && let Some(cached) = db_ref.get_online_search(&key)
        {
            return Ok(cached);
        }
        let res = lookup_acoustid_by_fingerprint(duration_secs, &fingerprint, &req.acoustid_api_key);
        match &res {
            Ok(list) => {
                if let Some(key) = build_search_cache_key(req, Some((duration_secs, &fingerprint)))
                    && let Some(ref db_ref) = db
                    && let Err(e) = db_ref.put_online_search(&key, "AcoustId", list)
                {
                    tracing::warn!(error = %e, "Failed caching AcoustID search results");
                }
            }
            Err(e) => {
                tracing::warn!(provider = %req.provider.label(), error = %e, "Online search failed");
            }
        }
        return res;
    }

    let cache_key = build_search_cache_key(req, None);
    if let (Some(key), Some(db_ref)) = (&cache_key, db.as_deref())
        && let Some(cached) = db_ref.get_online_search(key)
    {
        return Ok(cached);
    }

    let res = match &req.provider {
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
    };
    match &res {
        Ok(list) => {
            if let (Some(key), Some(db_ref)) = (&cache_key, db.as_deref())
                && let Err(e) = db_ref.put_online_search(key, &req.provider.label(), list)
            {
                tracing::warn!(error = %e, "Failed caching online search results");
            }
        }
        Err(e) => {
            tracing::warn!(provider = %req.provider.label(), error = %e, "Online search failed");
        }
    }
    res
}

pub type OnlineReleaseFetchResult = (
    Result<MbReleaseDetail, String>,
    Option<Result<Vec<CoverArt>, String>>,
);

pub fn execute_online_release_fetch(
    req: &OnlineReleaseFetchRequest,
) -> OnlineReleaseFetchResult {
    execute_online_release_fetch_cached(req, None)
}

pub fn execute_online_release_fetch_cached(
    req: &OnlineReleaseFetchRequest,
    mut db: Option<&mut LibraryDb>,
) -> OnlineReleaseFetchResult {
    let cache_key = build_release_cache_key(req);
    if let Some(ref db_ref) = db
        && let Some((detail, covers_opt)) = db_ref.get_online_release(&cache_key)
    {
        let covers_res = if req.fetch_cover {
            covers_opt.map(Ok)
        } else {
            None
        };
        if !req.fetch_cover || covers_res.is_some() {
            return (Ok(detail), covers_res);
        }
    }

    let (d, c) = match &req.provider {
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
            let max_imgs = if req.discogs_multi_cover { 5 } else { 1 };
            fetch_discogs_release_and_covers(
                &req.id,
                &req.discogs_token,
                req.fetch_cover,
                max_imgs,
            )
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
    };
    if let Err(ref e) = d {
        tracing::warn!(provider = %req.provider.label(), id = %req.id, error = %e, "Online release fetch failed");
    }
    if let Some(Err(ref e)) = c {
        tracing::warn!(provider = %req.provider.label(), id = %req.id, error = %e, "Online cover fetch failed");
    }
    if let (Ok(detail), Some(db_ref)) = (&d, db.as_deref_mut()) {
        let covers_to_cache = match &c {
            Some(Ok(list)) => Some(list.as_slice()),
            Some(Err(_)) => None,
            None => Some(&[][..]),
        };
        if (!req.fetch_cover || covers_to_cache.is_some())
            && let Err(e) = db_ref.put_online_release(
                &cache_key,
                &req.provider.label(),
                detail,
                covers_to_cache,
            )
        {
            tracing::warn!(error = %e, "Failed caching online release detail");
        }
    }
    (d, c)
}

