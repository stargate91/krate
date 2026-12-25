use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::model::CoverArt;
use crate::core::musicbrainz::{
    MbReleaseDetail, MbReleaseSummary, MbTrackEntry, build_agent, encode_query_component,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSourceDef {
    pub name: String,
    pub base_search_url: String,
    pub base_release_url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub results_array_path: String,
    pub search_mappings: SearchFieldMappings,
    pub release_mappings: ReleaseFieldMappings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchFieldMappings {
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub track_count: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub filter_field: Option<String>,
    #[serde(default)]
    pub filter_equals: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseFieldMappings {
    #[serde(default)]
    pub release_object_path: String,
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub year: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub cover_url_replace: Option<(String, String)>,
    pub tracks_array_path: String,
    #[serde(default)]
    pub track_filter_field: Option<String>,
    #[serde(default)]
    pub track_filter_equals: Option<String>,
    pub track_title: String,
    #[serde(default)]
    pub track_artist: String,
    #[serde(default)]
    pub track_number: String,
    #[serde(default)]
    pub track_disc: String,
    #[serde(default)]
    pub track_duration_ms: String,
}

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

pub fn build_itunes_search_url(artist: &str, album: &str, opts: &ItunesSearchOptions) -> Result<String, String> {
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
    let root: Value =
        serde_json::from_str(body).map_err(|e| format!("iTunes/Apple Music JSON parse error: {e}"))?;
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
            credits.push(("WWW".to_string(), view_url.replace("itunes.apple.com", "music.apple.com")));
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
        year: json_extract_string(rel_obj, "releaseDate").chars().take(4).collect(),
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

pub fn builtin_web_sources() -> Vec<WebSourceDef> {
    vec![WebSourceDef {
        name: "iTunes Store".to_string(),
        base_search_url: "https://itunes.apple.com/search?term={query}&entity=album&limit=20"
            .to_string(),
        base_release_url: "https://itunes.apple.com/lookup?id={id}&entity=song&limit=200"
            .to_string(),
        headers: HashMap::new(),
        results_array_path: "results".to_string(),
        search_mappings: SearchFieldMappings {
            id: "collectionId".to_string(),
            title: "collectionName".to_string(),
            artist: "artistName".to_string(),
            date: "releaseDate".to_string(),
            country: "country".to_string(),
            track_count: "trackCount".to_string(),
            label: "copyright".to_string(),
            filter_field: None,
            filter_equals: None,
        },
        release_mappings: ReleaseFieldMappings {
            release_object_path: "results[0]".to_string(),
            id: "collectionId".to_string(),
            title: "collectionName".to_string(),
            artist: "artistName".to_string(),
            year: "releaseDate".to_string(),
            genre: "primaryGenreName".to_string(),
            label: "copyright".to_string(),
            country: "country".to_string(),
            cover_url: "artworkUrl100".to_string(),
            cover_url_replace: Some(("100x100bb".to_string(), "600x600bb".to_string())),
            tracks_array_path: "results".to_string(),
            track_filter_field: Some("wrapperType".to_string()),
            track_filter_equals: Some("track".to_string()),
            track_title: "trackName".to_string(),
            track_artist: "artistName".to_string(),
            track_number: "trackNumber".to_string(),
            track_disc: "discNumber".to_string(),
            track_duration_ms: "trackTimeMillis".to_string(),
        },
    }]
}

pub fn default_websources_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("krate").join("websources")
    } else if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(".config").join("krate").join("websources")
    } else {
        PathBuf::from("websources")
    }
}

pub fn load_web_sources(extra_dir: Option<&Path>) -> Vec<WebSourceDef> {
    let mut sources = builtin_web_sources();
    let dir = extra_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(default_websources_dir);
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                && let Ok(text) = std::fs::read_to_string(&p)
                && let Ok(def) = serde_json::from_str::<WebSourceDef>(&text)
            {
                sources.push(def);
            }
        }
    }
    sources
}

pub fn json_get_value<'a>(mut cur: &'a Value, path: &str) -> Option<&'a Value> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Some(cur);
    }
    for segment in trimmed.split('.') {
        let mut s = segment;
        while let Some(br_start) = s.find('[') {
            let key = &s[..br_start];
            if !key.is_empty() {
                cur = cur.get(key)?;
            }
            let after = &s[br_start + 1..];
            let br_end = after.find(']')?;
            let idx: usize = after[..br_end].parse().ok()?;
            cur = cur.get(idx)?;
            s = &after[br_end + 1..];
        }
        if !s.is_empty() {
            cur = cur.get(s)?;
        }
    }
    Some(cur)
}

pub fn json_extract_string(root: &Value, path: &str) -> String {
    let Some(val) = json_get_value(root, path) else {
        return String::new();
    };
    match val {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Array(arr) => arr
            .iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(r"\\"),
        _ => String::new(),
    }
}

pub fn parse_websource_search_json(
    def: &WebSourceDef,
    body: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| format!("{} JSON parse error: {e}", def.name))?;
    let arr_val = json_get_value(&root, &def.results_array_path)
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            format!(
                "{}: results array not found at '{}'",
                def.name, def.results_array_path
            )
        })?;

    let mut out = Vec::new();
    for (idx, item) in arr_val.iter().enumerate() {
        if let (Some(ff), Some(fe)) = (
            &def.search_mappings.filter_field,
            &def.search_mappings.filter_equals,
        ) && json_extract_string(item, ff) != *fe
        {
            continue;
        }
        let id = json_extract_string(item, &def.search_mappings.id);
        let title = json_extract_string(item, &def.search_mappings.title);
        if id.is_empty() && title.is_empty() {
            continue;
        }
        let date_raw = json_extract_string(item, &def.search_mappings.date);
        let date: String = date_raw.chars().take(10).collect();
        let track_count = json_extract_string(item, &def.search_mappings.track_count)
            .parse::<usize>()
            .unwrap_or(0);
        out.push(MbReleaseSummary {
            id,
            title,
            artist: json_extract_string(item, &def.search_mappings.artist),
            date,
            country: json_extract_string(item, &def.search_mappings.country),
            track_count,
            score: (100usize.saturating_sub(idx * 2)) as u32,
            label: json_extract_string(item, &def.search_mappings.label),
            catalog_no: String::new(),
        });
    }
    Ok(out)
}

pub fn parse_websource_release_json(
    def: &WebSourceDef,
    fallback_id: &str,
    body: &str,
) -> Result<(MbReleaseDetail, Option<String>), String> {
    let root: Value =
        serde_json::from_str(body).map_err(|e| format!("{} JSON parse error: {e}", def.name))?;
    let rel_obj = json_get_value(&root, &def.release_mappings.release_object_path).unwrap_or(&root);
    let m = &def.release_mappings;

    let id = {
        let extracted = json_extract_string(rel_obj, &m.id);
        if extracted.is_empty() {
            fallback_id.to_string()
        } else {
            extracted
        }
    };
    let album_artist = json_extract_string(rel_obj, &m.artist);
    let year: String = json_extract_string(rel_obj, &m.year).chars().take(4).collect();
    let mut cover_url = json_extract_string(rel_obj, &m.cover_url);
    if !cover_url.is_empty()
        && let Some((from, to)) = &m.cover_url_replace
    {
        cover_url = cover_url.replace(from, to);
    }

    let arr = json_get_value(&root, &m.tracks_array_path)
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut filtered_items = Vec::new();
    for item in arr {
        if let (Some(ff), Some(fe)) = (&m.track_filter_field, &m.track_filter_equals)
            && json_extract_string(&item, ff) != *fe
        {
            continue;
        }
        filtered_items.push(item);
    }

    let mut disc_counts: HashMap<u32, usize> = HashMap::new();
    let mut parsed_rows = Vec::new();
    let mut disc_total = 1u32;
    for (idx, item) in filtered_items.iter().enumerate() {
        let disc = json_extract_string(item, &m.track_disc)
            .parse::<u32>()
            .unwrap_or(1)
            .max(1);
        disc_total = disc_total.max(disc);
        *disc_counts.entry(disc).or_insert(0) += 1;
        let pos = json_extract_string(item, &m.track_number)
            .parse::<u32>()
            .unwrap_or((idx + 1) as u32);
        let tr_artist = {
            let s = json_extract_string(item, &m.track_artist);
            if s.is_empty() { album_artist.clone() } else { s }
        };
        let dur_ms = json_extract_string(item, &m.track_duration_ms)
            .parse::<u64>()
            .ok();
        parsed_rows.push((
            disc,
            pos,
            json_extract_string(item, &m.track_title),
            tr_artist,
            dur_ms,
        ));
    }

    let tracks = parsed_rows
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
        title: json_extract_string(rel_obj, &m.title),
        artist: album_artist,
        year,
        genre: json_extract_string(rel_obj, &m.genre),
        label: json_extract_string(rel_obj, &m.label),
        catalog_no: String::new(),
        country: json_extract_string(rel_obj, &m.country),
        barcode: String::new(),
        release_type: String::new(),
        mb_album_id: String::new(),
        mb_artist_id: String::new(),
        release_group_id: String::new(),
        tracks,
        disc_total,
        credits: Vec::new(),
    };
    Ok((detail, (!cover_url.is_empty()).then_some(cover_url)))
}

pub fn search_websource(
    def: &WebSourceDef,
    artist: &str,
    album: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    let joined = format!("{} {}", artist.trim(), album.trim()).trim().to_string();
    if joined.is_empty() {
        return Err("Enter an artist or album query.".to_string());
    }
    let url = def
        .base_search_url
        .replace("{artist}", &encode_query_component(artist.trim()))
        .replace("{album}", &encode_query_component(album.trim()))
        .replace("{query}", &encode_query_component(&joined));

    let agent = build_agent();
    let mut req = agent.get(&url).header("User-Agent", "Krate/0.1.0");
    for (k, v) in &def.headers {
        req = req.header(k, v);
    }
    let body = req
        .call()
        .map_err(|e| format!("{} search failed: {e}", def.name))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("{} read error: {e}", def.name))?;
    parse_websource_search_json(def, &body)
}

pub fn fetch_websource_release(
    def: &WebSourceDef,
    id: &str,
    fetch_cover: bool,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    let url = def
        .base_release_url
        .replace("{id}", &encode_query_component(id.trim()));
    let agent = build_agent();
    let mut req = agent.get(&url).header("User-Agent", "Krate/0.1.0");
    for (k, v) in &def.headers {
        req = req.header(k, v);
    }
    let body = match req
        .call()
        .map_err(|e| format!("{} release fetch failed: {e}", def.name))
        .and_then(|resp| {
            resp.into_body()
                .read_to_string()
                .map_err(|e| format!("{} read error: {e}", def.name))
        }) {
        Ok(b) => b,
        Err(e) => return (Err(e), None),
    };

    match parse_websource_release_json(def, id, &body) {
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

