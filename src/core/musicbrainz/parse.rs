use serde::Deserialize;

use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    releases: Vec<ApiRelease>,
}

#[derive(Debug, Deserialize)]
struct ApiRelease {
    id: String,
    title: String,
    #[serde(default)]
    score: Option<u32>,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    country: Option<String>,
    #[serde(default)]
    barcode: Option<String>,
    #[serde(rename = "release-group", default)]
    release_group: Option<ApiReleaseGroup>,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<ApiArtistCredit>,
    #[serde(rename = "track-count", default)]
    track_count: Option<usize>,
    #[serde(rename = "label-info", default)]
    label_info: Vec<ApiLabelInfo>,
    #[serde(default)]
    media: Vec<ApiMedium>,
}

#[derive(Debug, Deserialize)]
struct ApiReleaseGroup {
    #[serde(default)]
    id: Option<String>,
    #[serde(rename = "primary-type", default)]
    primary_type: Option<String>,
    #[serde(rename = "secondary-types", default)]
    secondary_types: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ApiLabelInfo {
    #[serde(rename = "catalog-number", default)]
    catalog_number: Option<String>,
    label: Option<ApiLabel>,
}

#[derive(Debug, Deserialize)]
struct ApiLabel {
    name: String,
}

#[derive(Debug, Deserialize)]
struct ApiArtistCredit {
    name: Option<String>,
    #[serde(default)]
    joinphrase: Option<String>,
    artist: Option<ApiArtist>,
}

#[derive(Debug, Deserialize)]
struct ApiArtist {
    #[serde(default)]
    id: Option<String>,
    name: String,
}

#[derive(Debug, Deserialize)]
struct ApiMedium {
    #[serde(default)]
    position: Option<u32>,
    #[serde(default)]
    tracks: Vec<ApiTrack>,
}

#[derive(Debug, Deserialize)]
struct ApiTrack {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    position: Option<u32>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    length: Option<u64>,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<ApiArtistCredit>,
    recording: Option<ApiRecording>,
}

#[derive(Debug, Deserialize)]
struct ApiRecording {
    #[serde(default)]
    id: Option<String>,
    title: Option<String>,
    #[serde(rename = "artist-credit", default)]
    artist_credit: Vec<ApiArtistCredit>,
    #[serde(default)]
    isrcs: Vec<String>,
}

fn format_artist_credit(credits: &[ApiArtistCredit]) -> String {
    let mut out = String::new();
    for c in credits {
        if let Some(name) = c
            .name
            .as_deref()
            .or_else(|| c.artist.as_ref().map(|a| a.name.as_str()))
        {
            out.push_str(name);
        }
        if let Some(join) = &c.joinphrase {
            out.push_str(join);
        }
    }
    out.trim().to_string()
}

pub fn parse_mb_search_json(json_str: &str) -> Result<Vec<MbReleaseSummary>, String> {
    let resp: SearchResponse =
        serde_json::from_str(json_str).map_err(|e| format!("MusicBrainz JSON parse error: {e}"))?;

    Ok(resp
        .releases
        .into_iter()
        .map(|r| {
            let label = r
                .label_info
                .first()
                .and_then(|li| li.label.as_ref().map(|l| l.name.clone()))
                .unwrap_or_default();
            let catalog_no = r
                .label_info
                .first()
                .and_then(|li| li.catalog_number.clone())
                .unwrap_or_default();
            let preview_url = format!("https://musicbrainz.org/release/{}", r.id);
            MbReleaseSummary {
                id: r.id,
                title: r.title,
                artist: format_artist_credit(&r.artist_credit),
                date: r.date.unwrap_or_default(),
                country: r.country.unwrap_or_default(),
                track_count: r.track_count.unwrap_or(0),
                score: r.score.unwrap_or(0),
                label,
                catalog_no,
                preview_url,
                ..Default::default()
            }
        })
        .collect())
}

pub fn parse_mb_release_json(json_str: &str) -> Result<MbReleaseDetail, String> {
    let r: ApiRelease =
        serde_json::from_str(json_str).map_err(|e| format!("MusicBrainz release JSON error: {e}"))?;

    let album_artist = format_artist_credit(&r.artist_credit);
    let mb_artist_id = r
        .artist_credit
        .first()
        .and_then(|c| c.artist.as_ref().and_then(|a| a.id.clone()))
        .unwrap_or_default();
    let raw_date = r.date.as_deref().unwrap_or("").trim();
    let year = raw_date.chars().take(4).collect::<String>();
    let release_date = if raw_date.len() > 4 {
        raw_date.to_string()
    } else {
        String::new()
    };
    let label = r
        .label_info
        .first()
        .and_then(|li| li.label.as_ref().map(|l| l.name.clone()))
        .unwrap_or_default();
    let catalog_no = r
        .label_info
        .first()
        .and_then(|li| li.catalog_number.clone())
        .unwrap_or_default();
    let country = r.country.unwrap_or_default();
    let barcode = r.barcode.unwrap_or_default();
    let (release_group_id, release_type) = match r.release_group {
        Some(rg) => {
            let mut types = Vec::new();
            if let Some(pt) = rg.primary_type {
                types.push(pt);
            }
            types.extend(rg.secondary_types);
            (rg.id.unwrap_or_default(), types.join("; "))
        }
        None => (String::new(), String::new()),
    };

    let disc_total = r.media.len().max(1) as u32;
    let mut tracks = Vec::new();
    for (medium_idx, medium) in r.media.into_iter().enumerate() {
        let disc = medium.position.unwrap_or((medium_idx + 1) as u32);
        let total_in_disc = medium.tracks.len();
        for (t_idx, tr) in medium.tracks.into_iter().enumerate() {
            let title = tr
                .title
                .or_else(|| tr.recording.as_ref().and_then(|rec| rec.title.clone()))
                .unwrap_or_default();
            let mut tr_artist = format_artist_credit(&tr.artist_credit);
            if tr_artist.is_empty()
                && let Some(rec) = &tr.recording
            {
                tr_artist = format_artist_credit(&rec.artist_credit);
            }
            if tr_artist.is_empty() {
                tr_artist = album_artist.clone();
            }
            let (recording_id, isrc) = match tr.recording {
                Some(rec) => (
                    rec.id.unwrap_or_default(),
                    rec.isrcs.into_iter().next().unwrap_or_default(),
                ),
                None => (String::new(), String::new()),
            };
            let track_mbid = tr.id.unwrap_or_default();
            tracks.push(MbTrackEntry {
                disc,
                position: tr.position.unwrap_or((t_idx + 1) as u32),
                total_in_disc,
                title,
                artist: tr_artist,
                length_ms: tr.length,
                recording_id,
                track_mbid,
                isrc,
            });
        }
    }

    let release_url = if r.id.is_empty() {
        String::new()
    } else {
        format!("https://musicbrainz.org/release/{}", r.id)
    };
    Ok(MbReleaseDetail {
        mb_album_id: r.id.clone(),
        id: r.id,
        title: r.title,
        artist: album_artist,
        year,
        release_date,
        genre: String::new(),
        label,
        catalog_no,
        country,
        barcode,
        release_type,
        mb_artist_id,
        release_group_id,
        release_url,
        tracks,
        disc_total,
        credits: Vec::new(),
        ..Default::default()
    })
}

