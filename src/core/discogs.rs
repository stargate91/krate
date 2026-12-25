use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::core::model::{CoverArt, CoverKind};
use crate::core::online_http::{build_agent, detect_image_mime, encode_query_component};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

const USER_AGENT: &str = "Krate/0.1.0 (+https://github.com/stargate91/krate)";
static LAST_DISCOGS_REQUEST: Mutex<Option<Instant>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiscogsSearchMode {
    #[default]
    ArtistAlbum,
    ArtistTitle,
    ArtistYear,
    ReleaseId,
}

impl DiscogsSearchMode {
    pub const ALL: [Self; 4] = [
        Self::ArtistAlbum,
        Self::ArtistTitle,
        Self::ArtistYear,
        Self::ReleaseId,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ArtistAlbum => "Artist + Album",
            Self::ArtistTitle => "Artist + Title",
            Self::ArtistYear => "Artist + Year",
            Self::ReleaseId => "Release ID",
        }
    }

    pub fn secondary_label(self) -> &'static str {
        match self {
            Self::ArtistAlbum => "Album:",
            Self::ArtistTitle => "Track Title:",
            Self::ArtistYear => "Year:",
            Self::ReleaseId => "Release ID:",
        }
    }
}

pub fn clean_discogs_release_id(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_start_matches(['[', 'r', 'R'])
        .trim_end_matches(']')
        .trim();
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        trimmed.to_string()
    } else {
        raw.chars().filter(|c| c.is_ascii_digit()).collect()
    }
}

pub fn build_discogs_search_url(
    artist: &str,
    secondary: &str,
    mode: DiscogsSearchMode,
) -> Result<String, String> {
    let artist_t = artist.trim();
    let sec_t = secondary.trim();
    let mut url = String::from("https://api.discogs.com/database/search?type=release&per_page=25");
    match mode {
        DiscogsSearchMode::ArtistAlbum => {
            if artist_t.is_empty() && sec_t.is_empty() {
                return Err("Enter an artist, album title, or Discogs Release ID.".to_string());
            }
            if !artist_t.is_empty() {
                url.push_str("&artist=");
                url.push_str(&encode_query_component(artist_t));
            }
            if !sec_t.is_empty() {
                url.push_str("&release_title=");
                url.push_str(&encode_query_component(sec_t));
            }
        }
        DiscogsSearchMode::ArtistTitle => {
            if artist_t.is_empty() && sec_t.is_empty() {
                return Err("Enter an artist and/or track title for Discogs.".to_string());
            }
            if !artist_t.is_empty() {
                url.push_str("&artist=");
                url.push_str(&encode_query_component(artist_t));
            }
            if !sec_t.is_empty() {
                url.push_str("&track=");
                url.push_str(&encode_query_component(sec_t));
            }
        }
        DiscogsSearchMode::ArtistYear => {
            if artist_t.is_empty() && sec_t.is_empty() {
                return Err("Enter an artist and/or release year for Discogs.".to_string());
            }
            if !artist_t.is_empty() {
                url.push_str("&artist=");
                url.push_str(&encode_query_component(artist_t));
            }
            if !sec_t.is_empty() {
                url.push_str("&year=");
                url.push_str(&encode_query_component(sec_t));
            }
        }
        DiscogsSearchMode::ReleaseId => {
            let id = clean_discogs_release_id(if sec_t.is_empty() { artist_t } else { sec_t });
            if id.is_empty() {
                return Err("Enter a numeric Discogs Release ID.".to_string());
            }
            return Ok(format!("https://api.discogs.com/releases/{id}"));
        }
    }
    Ok(url)
}

fn enforce_discogs_rate_limit() {
    let min_gap = Duration::from_millis(1100);
    if let Ok(mut guard) = LAST_DISCOGS_REQUEST.lock() {
        if let Some(prev) = *guard {
            let elapsed = prev.elapsed();
            if elapsed < min_gap {
                std::thread::sleep(min_gap - elapsed);
            }
        }
        *guard = Some(Instant::now());
    }
}

#[derive(Debug, Deserialize)]
struct DiscogsSearchResponse {
    #[serde(default)]
    results: Vec<DiscogsSearchResult>,
}

#[derive(Debug, Deserialize)]
struct DiscogsSearchResult {
    id: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    year: Option<String>,
    #[serde(default)]
    country: Option<String>,
    #[serde(default)]
    catno: Option<String>,
    #[serde(default)]
    label: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct DiscogsReleaseApi {
    id: u64,
    title: String,
    #[serde(default)]
    year: Option<u32>,
    #[serde(default)]
    country: Option<String>,
    #[serde(default)]
    artists: Vec<DiscogsArtist>,
    #[serde(default)]
    extraartists: Vec<DiscogsExtraArtist>,
    #[serde(default)]
    labels: Vec<DiscogsLabel>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    styles: Vec<String>,
    #[serde(default)]
    tracklist: Vec<DiscogsTrack>,
    #[serde(default)]
    images: Vec<DiscogsImage>,
    #[serde(default)]
    identifiers: Vec<DiscogsIdentifier>,
}

#[derive(Debug, Deserialize)]
struct DiscogsIdentifier {
    #[serde(default, rename = "type")]
    id_type: String,
    #[serde(default)]
    value: String,
}

#[derive(Debug, Deserialize)]
struct DiscogsArtist {
    name: String,
    #[serde(default)]
    join: String,
}

#[derive(Debug, Deserialize)]
struct DiscogsExtraArtist {
    name: String,
    #[serde(default)]
    role: String,
}

#[derive(Debug, Deserialize)]
struct DiscogsLabel {
    name: String,
    #[serde(default)]
    catno: String,
}

#[derive(Debug, Deserialize)]
struct DiscogsTrack {
    #[serde(default)]
    position: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    duration: String,
    #[serde(default)]
    artists: Vec<DiscogsArtist>,
    #[serde(default, rename = "type_")]
    kind: String,
}

#[derive(Debug, Deserialize)]
struct DiscogsImage {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    uri: String,
}

fn clean_discogs_artist_name(raw: &str) -> String {
    // Discogs disambiguates artists like "Miles Davis (2)"
    if let Some(idx) = raw.rfind(" (") {
        let suffix = &raw[idx + 2..];
        if let Some(num) = suffix.strip_suffix(')')
            && !num.is_empty()
            && num.chars().all(|c| c.is_ascii_digit())
        {
            return raw[..idx].to_string();
        }
    }
    raw.to_string()
}

fn format_discogs_artists(artists: &[DiscogsArtist]) -> String {
    let mut out = String::new();
    for (idx, a) in artists.iter().enumerate() {
        out.push_str(&clean_discogs_artist_name(&a.name));
        if idx + 1 < artists.len() {
            if a.join.is_empty() {
                out.push_str(", ");
            } else {
                out.push(' ');
                out.push_str(a.join.trim());
                out.push(' ');
            }
        }
    }
    out.trim().to_string()
}

fn parse_discogs_duration_ms(s: &str) -> Option<u64> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.len() == 2 {
        let m: u64 = parts[0].parse().ok()?;
        let sec: u64 = parts[1].parse().ok()?;
        Some((m * 60 + sec) * 1000)
    } else {
        None
    }
}

pub fn search_discogs(
    artist: &str,
    album: &str,
    token: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    search_discogs_with_mode(artist, album, DiscogsSearchMode::ArtistAlbum, token)
}

pub fn search_discogs_with_mode(
    artist: &str,
    secondary: &str,
    mode: DiscogsSearchMode,
    token: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    let artist_t = artist.trim();
    let sec_t = secondary.trim();

    if mode == DiscogsSearchMode::ReleaseId
        || (mode == DiscogsSearchMode::ArtistAlbum
            && artist_t.is_empty()
            && sec_t.chars().all(|c| c.is_ascii_digit())
            && sec_t.len() >= 4)
    {
        let id = clean_discogs_release_id(if sec_t.is_empty() { artist_t } else { sec_t });
        if id.is_empty() {
            return Err("Enter a numeric Discogs Release ID.".to_string());
        }
        let detail = fetch_discogs_release(&id, token)?;
        return Ok(vec![MbReleaseSummary {
            id: detail.id,
            title: detail.title,
            artist: detail.artist,
            date: detail.year,
            country: detail.country,
            track_count: detail.tracks.len(),
            score: 100,
            label: detail.label,
            catalog_no: detail.catalog_no,
        }]);
    }

    let url = build_discogs_search_url(artist_t, sec_t, mode)?;

    let agent = build_agent();
    enforce_discogs_rate_limit();
    let mut req = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json");
    if !token.trim().is_empty() {
        req = req.header("Authorization", &format!("Discogs token={}", token.trim()));
    }

    let body = req
        .call()
        .map_err(|e| format!("Discogs search failed (Tip: add a personal token for higher limits): {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Discogs read error: {e}"))?;

    parse_discogs_search_json(&body)
}

/// Parses a Discogs `/database/search` JSON payload into release summaries.
pub fn parse_discogs_search_json(json_str: &str) -> Result<Vec<MbReleaseSummary>, String> {
    let resp: DiscogsSearchResponse =
        serde_json::from_str(json_str).map_err(|e| format!("Discogs JSON parse error: {e}"))?;

    Ok(resp
        .results
        .into_iter()
        .enumerate()
        .map(|(idx, r)| {
            let (art, tit) = match r.title.split_once(" - ") {
                Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
                None => (String::new(), r.title.clone()),
            };
            MbReleaseSummary {
                id: r.id.to_string(),
                title: tit,
                artist: art,
                date: r.year.unwrap_or_default(),
                country: r.country.unwrap_or_default(),
                track_count: 0,
                score: (100usize.saturating_sub(idx * 3)) as u32,
                label: r.label.into_iter().next().unwrap_or_default(),
                catalog_no: r.catno.unwrap_or_default(),
            }
        })
        .collect())
}

/// Parses Discogs position strings like `"1-03"`, `"2-12"`, `"CD2-5"`, `"A1"`, `"C2"`, `"04"`.
pub fn parse_discogs_position(raw: &str, default_disc: u32, fallback_track: u32) -> (u32, u32) {
    let s = raw.trim();
    if let Some((left, right)) = s.split_once('-') {
        let d_digits: String = left.chars().filter(|c| c.is_ascii_digit()).collect();
        let t_digits: String = right.chars().filter(|c| c.is_ascii_digit()).collect();
        if let (Ok(d), Ok(t)) = (d_digits.parse::<u32>(), t_digits.parse::<u32>()) {
            return (d.max(1), t);
        }
    }
    if let Some(first_ch) = s.chars().next()
        && first_ch.is_ascii_alphabetic()
        && s[first_ch.len_utf8()..].chars().all(|c| c.is_ascii_digit())
    {
        let side_idx = (first_ch.to_ascii_uppercase() as u8).saturating_sub(b'A') as u32;
        let disc = (side_idx / 2) + 1;
        let track = s[first_ch.len_utf8()..]
            .parse::<u32>()
            .unwrap_or(fallback_track);
        return (disc, track);
    }
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    let track = digits.parse::<u32>().unwrap_or(fallback_track);
    (default_disc.max(1), track)
}

pub fn parse_discogs_release_json(json_str: &str) -> Result<MbReleaseDetail, String> {
    let rel: DiscogsReleaseApi =
        serde_json::from_str(json_str).map_err(|e| format!("Discogs release JSON error: {e}"))?;

    let album_artist = format_discogs_artists(&rel.artists);
    let label = rel
        .labels
        .first()
        .map(|l| clean_discogs_artist_name(&l.name))
        .unwrap_or_default();
    let catalog_no = rel
        .labels
        .first()
        .map(|l| l.catno.clone())
        .unwrap_or_default();
    let barcode = rel
        .identifiers
        .iter()
        .find(|i| i.id_type.eq_ignore_ascii_case("barcode"))
        .map(|i| i.value.clone())
        .unwrap_or_default();
    let genre = if !rel.styles.is_empty() {
        rel.styles.join(r"\\")
    } else {
        rel.genres.join(r"\\")
    };

    let mut current_disc = 1u32;
    let mut parsed_tracks = Vec::new();
    let mut disc_totals: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    let mut disc_total = 1u32;

    for tr in &rel.tracklist {
        if tr.kind == "heading" {
            let digits: String = tr.title.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Ok(d) = digits.parse::<u32>()
                && d >= 1
                && d <= 99
            {
                current_disc = d;
            }
            continue;
        }
        if !tr.kind.is_empty() && tr.kind != "track" {
            continue;
        }
        let fallback_pos = (parsed_tracks.len() + 1) as u32;
        let (disc, pos) = parse_discogs_position(&tr.position, current_disc, fallback_pos);
        disc_total = disc_total.max(disc);
        *disc_totals.entry(disc).or_insert(0) += 1;
        let tr_artist = if tr.artists.is_empty() {
            album_artist.clone()
        } else {
            format_discogs_artists(&tr.artists)
        };
        parsed_tracks.push((
            disc,
            pos,
            tr.title.clone(),
            tr_artist,
            parse_discogs_duration_ms(&tr.duration),
        ));
    }

    let tracks = parsed_tracks
        .into_iter()
        .map(|(disc, position, title, artist, length_ms)| MbTrackEntry {
            disc,
            position,
            total_in_disc: disc_totals.get(&disc).copied().unwrap_or(0),
            title,
            artist,
            length_ms,
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        })
        .collect();

    let credits: Vec<(String, String)> = rel
        .extraartists
        .iter()
        .filter(|ea| !ea.name.trim().is_empty() && !ea.role.trim().is_empty())
        .map(|ea| {
            let role = ea.role.trim().to_ascii_uppercase();
            let key = if role.contains("PRODUC") {
                "PRODUCER".to_string()
            } else if role.contains("REMIX") {
                "REMIXER".to_string()
            } else if role.contains("MIX") {
                "MIXER".to_string()
            } else if role.contains("CONDUCT") {
                "CONDUCTOR".to_string()
            } else if role.contains("ENGINEER") {
                "ENGINEER".to_string()
            } else {
                "INVOLVEDPEOPLE".to_string()
            };
            (key, clean_discogs_artist_name(&ea.name))
        })
        .collect();

    Ok(MbReleaseDetail {
        id: rel.id.to_string(),
        title: rel.title,
        artist: album_artist,
        year: rel.year.map(|y| y.to_string()).unwrap_or_default(),
        genre,
        label,
        catalog_no,
        country: rel.country.unwrap_or_default(),
        barcode,
        release_type: String::new(),
        mb_album_id: String::new(),
        mb_artist_id: String::new(),
        release_group_id: String::new(),
        tracks,
        disc_total,
        credits,
    })
}

pub fn fetch_discogs_release(release_id: &str, token: &str) -> Result<MbReleaseDetail, String> {
    let url = format!("https://api.discogs.com/releases/{}", release_id.trim());
    let agent = build_agent();
    enforce_discogs_rate_limit();
    let mut req = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json");
    if !token.trim().is_empty() {
        req = req.header("Authorization", &format!("Discogs token={}", token.trim()));
    }

    let body = req
        .call()
        .map_err(|e| format!("Discogs release lookup failed: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("Discogs release read error: {e}"))?;

    parse_discogs_release_json(&body)
}

pub fn fetch_discogs_covers(
    release_id: &str,
    token: &str,
    max_images: usize,
) -> Result<Vec<CoverArt>, String> {
    let url = format!("https://api.discogs.com/releases/{}", release_id.trim());
    let agent = build_agent();
    enforce_discogs_rate_limit();
    let mut req = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json");
    if !token.trim().is_empty() {
        req = req.header("Authorization", &format!("Discogs token={}", token.trim()));
    }

    let rel: DiscogsReleaseApi = req
        .call()
        .map_err(|e| format!("Discogs cover metadata failed: {e}"))?
        .into_body()
        .read_json()
        .map_err(|e| format!("Discogs cover JSON error: {e}"))?;

    let mut urls: Vec<(CoverKind, String)> = Vec::new();
    for img in rel.images.iter().filter(|i| !i.uri.is_empty()) {
        let kind = if img.kind == "primary" {
            CoverKind::Front
        } else {
            CoverKind::Other
        };
        urls.push((kind, img.uri.clone()));
    }
    urls.sort_by_key(|(k, _)| if *k == CoverKind::Front { 0 } else { 1 });

    let mut covers = Vec::new();
    for (kind, img_url) in urls.into_iter().take(max_images.max(1)) {
        let mut img_req = agent.get(&img_url).header("User-Agent", USER_AGENT);
        if !token.trim().is_empty() {
            img_req = img_req.header("Authorization", &format!("Discogs token={}", token.trim()));
        }
        if let Ok(resp) = img_req.call()
            && let Ok(bytes) = resp.into_body().read_to_vec()
        {
            let mime = detect_image_mime(&bytes);
            let mut art = CoverArt::from_bytes(mime, bytes);
            art.pic_type = kind;
            covers.push(art);
        }
    }
    if covers.is_empty() {
        return Err("No cover image available on Discogs (token may be required).".to_string());
    }
    Ok(covers)
}

pub fn fetch_discogs_cover(release_id: &str, token: &str) -> Result<CoverArt, String> {
    fetch_discogs_covers(release_id, token, 1)?
        .into_iter()
        .next()
        .ok_or_else(|| "No cover image available on Discogs.".to_string())
}

