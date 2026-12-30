use crate::core::acoustid::{lookup_acoustid_by_fingerprint, run_fpcalc};
use crate::core::library_db::LibraryDb;
use crate::core::online_dispatch::{
    OnlineReleaseFetchRequest, OnlineReleaseFetchResult, OnlineSearchRequest,
    execute_online_release_fetch, execute_online_search,
};
use crate::core::online_types::{MbReleaseSummary, OnlineProvider};

fn build_search_cache_key(
    req: &OnlineSearchRequest,
    acoustid_fp: Option<(u64, &str)>,
) -> Option<String> {
    let prov = req.provider.label();
    let artist = req.artist.trim().to_ascii_lowercase();
    let album = req.album.trim().to_ascii_lowercase();
    match &req.provider {
        OnlineProvider::AcoustId => {
            let (dur, fp) = acoustid_fp?;
            Some(format!("search|AcoustId|{dur}|{fp}"))
        }
        OnlineProvider::GnuDb => {
            let durs: Vec<String> = req
                .track_durations_secs
                .iter()
                .map(|d| d.to_string())
                .collect();
            Some(format!("search|GnuDb|{}", durs.join(",")))
        }
        OnlineProvider::Discogs => Some(format!(
            "search_v2|Discogs|{:?}|{artist}|{album}",
            req.discogs_mode
        )),
        OnlineProvider::AppleMusic | OnlineProvider::Itunes => Some(format!(
            "search|{prov}|{}:{}|{artist}|{album}",
            req.itunes_opts.country, req.itunes_opts.cover_size
        )),
        OnlineProvider::Bandcamp => Some(format!("search|Bandcamp|{artist}|{album}")),
        _ => Some(format!("search|{prov}|{artist}|{album}")),
    }
}

fn build_release_cache_key(req: &OnlineReleaseFetchRequest) -> String {
    let prov = req.provider.label();
    let id = req.id.trim();
    match &req.provider {
        OnlineProvider::MusicBrainz | OnlineProvider::AcoustId => format!(
            "release_v2|{prov}|{id}|cov={}|res={:?}|all={}",
            req.fetch_cover, req.mb_cover_resolution, req.mb_fetch_all_covers
        ),
        OnlineProvider::Discogs => format!(
            "release_v2|Discogs|{id}|cov={}|multi={}",
            req.fetch_cover, req.discogs_multi_cover
        ),
        OnlineProvider::AppleMusic | OnlineProvider::Itunes => format!(
            "release_v2|{prov}|{id}|cov={}|c={}|sz={}",
            req.fetch_cover, req.itunes_opts.country, req.itunes_opts.cover_size
        ),
        OnlineProvider::Bandcamp => format!(
            "release_v2|Bandcamp|{id}|cov={}|df={:?}|hq={}|tr={}",
            req.fetch_cover,
            req.bandcamp_opts.date_format,
            req.bandcamp_opts.highest_quality_cover,
            req.bandcamp_opts.include_tracks
        ),
        _ => format!("release_v2|{prov}|{id}|cov={}", req.fetch_cover),
    }
}

/// Searches online release providers with SQLite caching (including AcoustID fingerprint caching).
pub fn execute_online_search_cached(
    req: &OnlineSearchRequest,
    db: Option<&mut LibraryDb>,
) -> Result<Vec<MbReleaseSummary>, String> {
    if req.provider == OnlineProvider::AcoustId {
        return execute_acoustid_search_cached(req, db);
    }

    let cache_key = build_search_cache_key(req, None);
    if let (Some(key), Some(db_ref)) = (&cache_key, db.as_deref())
        && let Some(cached) = db_ref.get_online_search(key)
    {
        return Ok(cached);
    }

    let res = execute_online_search(req);
    if let Ok(list) = &res
        && let (Some(key), Some(db_ref)) = (&cache_key, db.as_deref())
        && let Err(e) = db_ref.put_online_search(key, &req.provider.label(), list)
    {
        tracing::warn!(error = %e, "Failed caching online search results");
    }
    res
}

fn execute_acoustid_search_cached(
    req: &OnlineSearchRequest,
    db: Option<&mut LibraryDb>,
) -> Result<Vec<MbReleaseSummary>, String> {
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

    let cache_key = build_search_cache_key(req, Some((duration_secs, &fingerprint)));
    if let (Some(key), Some(db_ref)) = (&cache_key, db.as_deref())
        && let Some(cached) = db_ref.get_online_search(key)
    {
        return Ok(cached);
    }

    let res = lookup_acoustid_by_fingerprint(duration_secs, &fingerprint);
    match &res {
        Ok(list) => {
            if let (Some(key), Some(db_ref)) = (&cache_key, db.as_deref())
                && let Err(e) = db_ref.put_online_search(key, "AcoustId", list)
            {
                tracing::warn!(error = %e, "Failed caching AcoustID search results");
            }
        }
        Err(e) => {
            tracing::warn!(provider = %req.provider.label(), error = %e, "Online search failed");
        }
    }
    res
}

/// Fetches an online release detail and optional cover art with SQLite caching.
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

    let (d, c) = execute_online_release_fetch(req);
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

