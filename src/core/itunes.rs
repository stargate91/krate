use std::collections::HashMap;

use serde_json::Value;

use crate::core::model::CoverArt;
use crate::core::online_types::{
    MbReleaseDetail, MbReleaseSummary, MbTrackEntry, build_agent, encode_query_component,
};
use crate::core::websources::{
    builtin_web_sources, json_extract_string, parse_websource_search_json,
};

pub const ITUNES_COUNTRIES: &[(&str, &str)] = &[
    ("us", "United States (US)"),
    ("gb", "United Kingdom (GB)"),
    ("de", "Germany (DE)"),
    ("hu", "Hungary (HU)"),
    ("fr", "France (FR)"),
    ("jp", "Japan (JP)"),
    ("ca", "Canada (CA)"),
    ("au", "Australia (AU)"),
    ("nl", "Netherlands (NL)"),
    ("it", "Italy (IT)"),
    ("es", "Spain (ES)"),
    ("se", "Sweden (SE)"),
    ("pl", "Poland (PL)"),
    ("at", "Austria (AT)"),
    ("ch", "Switzerland (CH)"),
    ("be", "Belgium (BE)"),
    ("br", "Brazil (BR)"),
    ("kr", "South Korea (KR)"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItunesSearchOptions {
    pub country: String,
    pub cover_size: u32,
    pub apple_music_mode: bool,
}

impl Default for ItunesSearchOptions {
    fn default() -> Self {
        Self {
            country: "us".to_string(),
            cover_size: 1200,
            apple_music_mode: false,
        }
    }
}

pub fn build_itunes_search_url(
    artist: &str,
    album: &str,
    opts: &ItunesSearchOptions,
) -> Result<String, String> {
    let query = format!("{} {}", artist.trim(), album.trim()).trim().to_string();
    if query.is_empty() {
        return Err("Enter an artist or album query.".to_string());
    }
    let cc = if opts.country.trim().is_empty() {
        "us".to_string()
    } else {
        opts.country.trim().to_ascii_lowercase()
    };
    Ok(format!(
        "https://itunes.apple.com/search?term={}&entity=album&country={}&limit=25",
        encode_query_component(&query),
        encode_query_component(&cc)
    ))
}

pub fn build_itunes_lookup_url(id: &str, opts: &ItunesSearchOptions) -> String {
    let cc = if opts.country.trim().is_empty() {
        "us".to_string()
    } else {
        opts.country.trim().to_ascii_lowercase()
    };
    format!(
        "https://itunes.apple.com/lookup?id={}&entity=song&country={}&limit=200",
        encode_query_component(id.trim()),
        encode_query_component(&cc)
    )
}

pub fn rewrite_itunes_artwork_url(raw: &str, size: u32) -> String {
    let target = format!("{size}x{size}bb");
    for pat in ["100x100bb", "600x600bb", "300x300bb", "60x60bb"] {
        if raw.contains(pat) {
            return raw.replace(pat, &target);
        }
    }
    raw.to_string()
}

pub fn parse_itunes_release_json(
    fallback_id: &str,
    body: &str,
    opts: &ItunesSearchOptions,
) -> Result<(MbReleaseDetail, Option<String>), String> {
    let root: Value = serde_json::from_str(body)
        .map_err(|e| format!("iTunes/Apple Music JSON parse error: {e}"))?;
    let arr = root
        .get("results")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "iTunes/Apple Music results array not found.".to_string())?;
    let rel_obj = arr
        .first()
        .ok_or_else(|| "Release not found in iTunes/Apple Music response.".to_string())?;

    let id = {
        let s = json_extract_string(rel_obj, "collectionId");
        if s.is_empty() { fallback_id.to_string() } else { s }
    };
    let album_artist = json_extract_string(rel_obj, "artistName");
    let raw_cover = json_extract_string(rel_obj, "artworkUrl100");
    let cover_url = (!raw_cover.is_empty())
        .then(|| rewrite_itunes_artwork_url(&raw_cover, opts.cover_size.max(600)));

    let mut credits = Vec::new();
    let artist_id = json_extract_string(rel_obj, "artistId");
    if !id.is_empty() {
        credits.push(("ITUNESALBUMID".to_string(), id.clone()));
    }
    if !artist_id.is_empty() {
        credits.push(("ITUNESARTISTID".to_string(), artist_id));
    }
    let advisory = json_extract_string(rel_obj, "collectionExplicitness");
    if advisory.eq_ignore_ascii_case("explicit") {
        credits.push(("ITUNESADVISORY".to_string(), "1".to_string()));
    } else if advisory.eq_ignore_ascii_case("cleaned") {
        credits.push(("ITUNESADVISORY".to_string(), "2".to_string()));
    }
    if opts.apple_music_mode {
        let view_url = json_extract_string(rel_obj, "collectionViewUrl");
        if !view_url.is_empty() {
            credits.push((
                "WWW".to_string(),
                view_url.replace("itunes.apple.com", "music.apple.com"),
            ));
        }
    }

    let mut track_items = Vec::new();
    for item in arr {
        if json_extract_string(item, "wrapperType") == "track" {
            track_items.push(item);
        }
    }
    let mut disc_counts: HashMap<u32, usize> = HashMap::new();
    let mut disc_total = 1u32;
    let mut rows = Vec::new();
    for (idx, item) in track_items.iter().enumerate() {
        let disc = json_extract_string(item, "discNumber")
            .parse::<u32>()
            .unwrap_or(1)
            .max(1);
        disc_total = disc_total.max(disc);
        *disc_counts.entry(disc).or_insert(0) += 1;
        let pos = json_extract_string(item, "trackNumber")
            .parse::<u32>()
            .unwrap_or((idx + 1) as u32);
        let tr_artist = {
            let s = json_extract_string(item, "artistName");
            if s.is_empty() { album_artist.clone() } else { s }
        };
        let dur_ms = json_extract_string(item, "trackTimeMillis").parse::<u64>().ok();
        rows.push((
            disc,
            pos,
            json_extract_string(item, "trackName"),
            tr_artist,
            dur_ms,
        ));
    }
    let tracks = rows
        .into_iter()
        .map(|(disc, position, title, artist, length_ms)| MbTrackEntry {
            disc,
            position,
            total_in_disc: disc_counts.get(&disc).copied().unwrap_or(0),
            title,
            artist,
            length_ms,
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        })
        .collect();

    let detail = MbReleaseDetail {
        id,
        title: json_extract_string(rel_obj, "collectionName"),
        artist: album_artist,
        year: json_extract_string(rel_obj, "releaseDate")
            .chars()
            .take(4)
            .collect(),
        genre: json_extract_string(rel_obj, "primaryGenreName"),
        label: json_extract_string(rel_obj, "copyright"),
        catalog_no: String::new(),
        country: json_extract_string(rel_obj, "country"),
        barcode: String::new(),
        release_type: String::new(),
        mb_album_id: String::new(),
        mb_artist_id: String::new(),
        release_group_id: String::new(),
        tracks,
        disc_total,
        credits,
    };
    Ok((detail, cover_url))
}

pub fn search_itunes_with_options(
    artist: &str,
    album: &str,
    opts: &ItunesSearchOptions,
) -> Result<Vec<MbReleaseSummary>, String> {
    let url = build_itunes_search_url(artist, album, opts)?;
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", "Krate/0.1.0")
        .call()
        .map_err(|e| format!("iTunes/Apple Music search failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("iTunes/Apple Music read error: {e}"))?;
    let def = &builtin_web_sources()[0];
    parse_websource_search_json(def, &body)
}

pub fn fetch_itunes_release_with_options(
    id: &str,
    fetch_cover: bool,
    opts: &ItunesSearchOptions,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    let url = build_itunes_lookup_url(id, opts);
    let agent = build_agent();
    let body = match agent
        .get(&url)
        .header("User-Agent", "Krate/0.1.0")
        .call()
        .map_err(|e| format!("iTunes/Apple Music lookup failed: {e}"))
        .and_then(|r| {
            r.into_body()
                .read_to_string()
                .map_err(|e| format!("iTunes/Apple Music read error: {e}"))
        }) {
        Ok(b) => b,
        Err(e) => return (Err(e), None),
    };
    match parse_itunes_release_json(id, &body, opts) {
        Ok((detail, cover_url_opt)) => {
            let cover = if fetch_cover && let Some(cu) = cover_url_opt {
                Some(
                    agent
                        .get(&cu)
                        .header("User-Agent", "Krate/0.1.0")
                        .call()
                        .map_err(|e| format!("Cover download failed: {e}"))
                        .and_then(|r| {
                            r.into_body()
                                .read_to_vec()
                                .map_err(|e| format!("Cover read error: {e}"))
                        })
                        .map(|bytes| {
                            let mime = match image::guess_format(&bytes) {
                                Ok(image::ImageFormat::Png) => "image/png",
                                Ok(image::ImageFormat::WebP) => "image/webp",
                                _ => "image/jpeg",
                            };
                            CoverArt::from_bytes(mime, bytes)
                        }),
                )
            } else {
                None
            };
            (Ok(detail), cover)
        }
        Err(e) => (Err(e), None),
    }
}

