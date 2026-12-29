use serde::Deserialize;

use crate::core::model::CoverKind;
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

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
    #[serde(default)]
    format: Vec<String>,
    #[serde(default)]
    barcode: Vec<String>,
    #[serde(default)]
    uri: String,
    #[serde(default)]
    cover_image: String,
    #[serde(default)]
    thumb: String,
}

#[derive(Debug, Deserialize)]
struct DiscogsReleaseApi {
    id: u64,
    title: String,
    #[serde(default)]
    year: Option<u32>,
    #[serde(default)]
    released: String,
    #[serde(default)]
    uri: String,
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

fn extract_discogs_cover_info(cover_image: &str, thumb: &str) -> String {
    for url in [cover_image, thumb] {
        let u = url.trim();
        if u.is_empty() || u.ends_with("spacer.gif") {
            continue;
        }
        let mut h = None;
        let mut w = None;
        for seg in u.split('/') {
            if let Some(val) = seg.strip_prefix("h:")
                && val.chars().all(|c| c.is_ascii_digit())
                && !val.is_empty()
            {
                h = Some(val);
            } else if let Some(val) = seg.strip_prefix("w:")
                && val.chars().all(|c| c.is_ascii_digit())
                && !val.is_empty()
            {
                w = Some(val);
            }
        }
        if let (Some(wv), Some(hv)) = (w, h) {
            return format!("{wv}x{hv}");
        }
        return "Yes".to_string();
    }
    String::new()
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
            let format = r.format.join(", ");
            let barcode = r
                .barcode
                .into_iter()
                .map(|b| b.trim().to_string())
                .find(|b| !b.is_empty())
                .unwrap_or_default();
            let cover_info = extract_discogs_cover_info(&r.cover_image, &r.thumb);
            let preview_url = {
                let u = r.uri.trim();
                if u.starts_with("http://") || u.starts_with("https://") {
                    u.to_string()
                } else if u.starts_with('/') {
                    format!("https://www.discogs.com{u}")
                } else {
                    format!("https://www.discogs.com/release/{}", r.id)
                }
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
                format,
                barcode,
                cover_info,
                preview_url,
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

fn sorted_image_urls(images: &[DiscogsImage]) -> Vec<(CoverKind, String)> {
    let mut urls: Vec<(CoverKind, String)> = images
        .iter()
        .filter(|i| !i.uri.is_empty())
        .map(|img| {
            let kind = if img.kind == "primary" {
                CoverKind::Front
            } else {
                CoverKind::Other
            };
            (kind, img.uri.clone())
        })
        .collect();
    urls.sort_by_key(|(k, _)| if *k == CoverKind::Front { 0 } else { 1 });
    urls
}

/// Parses a Discogs release JSON payload into `MbReleaseDetail` plus prioritized image `(CoverKind, URL)` pairs.
pub fn parse_discogs_release_and_images_json(
    json_str: &str,
) -> Result<(MbReleaseDetail, Vec<(CoverKind, String)>), String> {
    let rel: DiscogsReleaseApi =
        serde_json::from_str(json_str).map_err(|e| format!("Discogs release JSON error: {e}"))?;

    let image_urls = sorted_image_urls(&rel.images);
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
                && (1..=99).contains(&d)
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

    let discogs_id = rel.id.to_string();
    let release_date = normalize_discogs_released(&rel.released);
    let year = rel
        .year
        .filter(|&y| y > 0)
        .map(|y| y.to_string())
        .or_else(|| {
            let y: String = release_date.chars().take(4).collect();
            (!y.is_empty()).then_some(y)
        })
        .unwrap_or_default();
    let release_url = {
        let trimmed = rel.uri.trim();
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            trimmed.to_string()
        } else if trimmed.starts_with('/') {
            format!("https://www.discogs.com{trimmed}")
        } else {
            format!("https://www.discogs.com/release/{discogs_id}")
        }
    };

    let detail = MbReleaseDetail {
        id: discogs_id.clone(),
        title: rel.title,
        artist: album_artist,
        year,
        release_date,
        genre,
        label,
        catalog_no,
        country: rel.country.unwrap_or_default(),
        barcode,
        release_type: String::new(),
        mb_album_id: String::new(),
        mb_artist_id: String::new(),
        release_group_id: String::new(),
        release_url,
        discogs_release_id: discogs_id,
        tracks,
        disc_total,
        credits,
    };

    Ok((detail, image_urls))
}

fn normalize_discogs_released(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    if let Some(rest) = t.strip_suffix("-00-00") {
        let _ = rest;
        return String::new();
    }
    if let Some(ym) = t.strip_suffix("-00") {
        return ym.to_string();
    }
    if t.len() <= 4 {
        return String::new();
    }
    t.to_string()
}

pub fn parse_discogs_release_json(json_str: &str) -> Result<MbReleaseDetail, String> {
    parse_discogs_release_and_images_json(json_str).map(|(detail, _)| detail)
}

pub fn parse_discogs_image_urls(json_str: &str) -> Result<Vec<(CoverKind, String)>, String> {
    let rel: DiscogsReleaseApi =
        serde_json::from_str(json_str).map_err(|e| format!("Discogs cover JSON error: {e}"))?;
    Ok(sorted_image_urls(&rel.images))
}

#[cfg(test)]
mod tests {
    use super::{normalize_discogs_released, parse_discogs_release_json};

    #[test]
    fn discogs_search_extracts_format_barcode_cover_and_preview_url() {
        let json = r#"{
            "results": [
                {
                    "id": 34665859,
                    "title": "Ishome - Carpet Watcher",
                    "year": "2025",
                    "country": "Russia",
                    "catno": "GXD006",
                    "label": ["Galaxiid"],
                    "format": ["File", "FLAC", "Album"],
                    "barcode": [],
                    "uri": "/release/34665859-Ishome-Carpet-Watcher",
                    "cover_image": "https://i.discogs.com/abc/rs:fit/g:sm/q:90/h:600/w:600/x.jpeg"
                },
                {
                    "id": 34571524,
                    "title": "Ishome - Carpet Watcher",
                    "year": "2025",
                    "country": "Russia",
                    "catno": "GXD006",
                    "label": ["Galaxiid"],
                    "format": ["Vinyl", "12\"", "Album"],
                    "barcode": ["406384 1A GXD006"],
                    "uri": "/release/34571524-Ishome-Carpet-Watcher",
                    "thumb": "https://i.discogs.com/thumb.jpeg"
                }
            ]
        }"#;
        let items = super::parse_discogs_search_json(json).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].format, "File, FLAC, Album");
        assert_eq!(items[0].cover_info, "600x600");
        assert_eq!(items[0].catalog_no, "GXD006");
        assert_eq!(
            items[0].preview_url,
            "https://www.discogs.com/release/34665859-Ishome-Carpet-Watcher"
        );
        assert_eq!(items[1].format, "Vinyl, 12\", Album");
        assert_eq!(items[1].barcode, "406384 1A GXD006");
        assert_eq!(items[1].cover_info, "Yes");
    }

    #[test]
    fn discogs_release_extracts_releasetime_id_and_url() {
        let json = r#"{
            "id": 34665859,
            "title": "Carpet Watcher",
            "year": 2025,
            "released": "2025-06-27",
            "uri": "https://www.discogs.com/release/34665859-Ishome-Carpet-Watcher",
            "artists": [{"name": "Ishome", "join": ""}],
            "tracklist": [{"position": "1", "title": "Nonbeliever,or", "duration": "3:52", "type_": "track"}]
        }"#;
        let d = parse_discogs_release_json(json).unwrap();
        assert_eq!(d.year, "2025");
        assert_eq!(d.release_date, "2025-06-27");
        assert_eq!(d.discogs_release_id, "34665859");
        assert_eq!(
            d.release_url,
            "https://www.discogs.com/release/34665859-Ishome-Carpet-Watcher"
        );
        assert_eq!(normalize_discogs_released("2025-06-00"), "2025-06");
        assert_eq!(normalize_discogs_released("2025-00-00"), "");
    }
}

