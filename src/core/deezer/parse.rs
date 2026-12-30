use serde::Deserialize;

use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

#[derive(Debug, Deserialize)]
struct DeezerApiError {
    #[serde(default, rename = "type")]
    err_type: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    code: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct DeezerSearchResp {
    #[serde(default)]
    data: Vec<DeezerSearchAlbum>,
    #[serde(default)]
    error: Option<DeezerApiError>,
}

#[derive(Debug, Deserialize)]
struct DeezerSearchAlbum {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    nb_tracks: usize,
    #[serde(default)]
    record_type: String,
    #[serde(default)]
    artist: Option<DeezerArtist>,
}

#[derive(Debug, Deserialize)]
struct DeezerArtist {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct DeezerAlbumApi {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    link: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    upc: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    release_date: String,
    #[serde(default)]
    record_type: String,
    #[serde(default)]
    cover_xl: String,
    #[serde(default)]
    cover_big: String,
    #[serde(default)]
    artist: Option<DeezerArtist>,
    #[serde(default)]
    genres: Option<DeezerGenresWrap>,
    #[serde(default)]
    tracks: Option<DeezerTracksWrap>,
    #[serde(default)]
    error: Option<DeezerApiError>,
}

#[derive(Debug, Deserialize)]
struct DeezerGenresWrap {
    #[serde(default)]
    data: Vec<DeezerGenreItem>,
}

#[derive(Debug, Deserialize)]
struct DeezerGenreItem {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct DeezerTracksWrap {
    #[serde(default)]
    data: Vec<DeezerTrackItem>,
}

#[derive(Debug, Deserialize)]
struct DeezerTrackItem {
    #[serde(default)]
    title: String,
    #[serde(default)]
    isrc: String,
    #[serde(default)]
    duration: u64,
    #[serde(default)]
    track_position: u32,
    #[serde(default)]
    disk_number: u32,
    #[serde(default)]
    artist: Option<DeezerArtist>,
}

pub fn parse_deezer_search_json(body: &str) -> Result<Vec<MbReleaseSummary>, String> {
    let resp: DeezerSearchResp =
        serde_json::from_str(body).map_err(|e| format!("Deezer JSON parse error: {e}"))?;
    if let Some(err) = resp.error {
        return Err(format!(
            "Deezer API error ({}{}): {}",
            err.err_type,
            err.code.map(|c| format!(" #{c}")).unwrap_or_default(),
            err.message
        ));
    }
    Ok(resp
        .data
        .into_iter()
        .enumerate()
        .map(|(idx, item)| {
            let preview_url = format!("https://www.deezer.com/album/{}", item.id);
            MbReleaseSummary {
                id: item.id.to_string(),
                title: item.title,
                artist: item.artist.map(|a| a.name).unwrap_or_default(),
                date: String::new(),
                country: String::new(),
                track_count: item.nb_tracks,
                score: (100usize.saturating_sub(idx * 2)) as u32,
                label: item.record_type,
                catalog_no: String::new(),
                preview_url,
                ..Default::default()
            }
        })
        .collect())
}

pub fn parse_deezer_release_json(body: &str) -> Result<(MbReleaseDetail, Option<String>), String> {
    let alb: DeezerAlbumApi =
        serde_json::from_str(body).map_err(|e| format!("Deezer album JSON error: {e}"))?;
    if let Some(err) = alb.error {
        return Err(format!(
            "Deezer API error ({}{}): {}",
            err.err_type,
            err.code.map(|c| format!(" #{c}")).unwrap_or_default(),
            err.message
        ));
    }
    let album_artist = alb.artist.map(|a| a.name).unwrap_or_default();
    let genre = alb
        .genres
        .and_then(|g| g.data.into_iter().next())
        .map(|g| g.name)
        .unwrap_or_default();
    let cover_url = if !alb.cover_xl.is_empty() {
        Some(alb.cover_xl)
    } else if !alb.cover_big.is_empty() {
        Some(alb.cover_big)
    } else {
        None
    };

    let raw_tracks = alb.tracks.map(|t| t.data).unwrap_or_default();
    let mut disc_counts = std::collections::HashMap::<u32, usize>::new();
    let mut disc_total = 1u32;
    for t in &raw_tracks {
        let d = t.disk_number.max(1);
        disc_total = disc_total.max(d);
        *disc_counts.entry(d).or_insert(0) += 1;
    }

    let tracks = raw_tracks
        .into_iter()
        .enumerate()
        .map(|(idx, t)| {
            let disc = t.disk_number.max(1);
            let pos = if t.track_position > 0 {
                t.track_position
            } else {
                (idx + 1) as u32
            };
            let tr_artist = t
                .artist
                .map(|a| a.name)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| album_artist.clone());
            MbTrackEntry {
                disc,
                position: pos,
                total_in_disc: disc_counts.get(&disc).copied().unwrap_or(0),
                title: t.title,
                artist: tr_artist,
                length_ms: (t.duration > 0).then_some(t.duration * 1000),
                recording_id: String::new(),
                track_mbid: String::new(),
                isrc: t.isrc,
            }
        })
        .collect();

    let release_url = if !alb.link.trim().is_empty() {
        alb.link.trim().to_string()
    } else if alb.id > 0 {
        format!("https://www.deezer.com/album/{}", alb.id)
    } else {
        String::new()
    };
    let release_date = if alb.release_date.trim().len() > 4 {
        alb.release_date.trim().to_string()
    } else {
        String::new()
    };

    let detail = MbReleaseDetail {
        id: alb.id.to_string(),
        title: alb.title,
        artist: album_artist,
        year: alb.release_date.chars().take(4).collect(),
        release_date,
        genre,
        label: alb.label,
        catalog_no: String::new(),
        country: String::new(),
        barcode: alb.upc,
        release_type: alb.record_type,
        release_url,
        tracks,
        disc_total,
        ..Default::default()
    };
    Ok((detail, cover_url))
}

