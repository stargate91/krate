use std::collections::HashMap;

use crate::core::model::{CoverArt, CoverEdit, Track};
use crate::core::online_types::{MbReleaseDetail, MbTrackEntry, OnlineImportFields};
use crate::core::text_util::levenshtein_chars_with_bufs;

/// Orders `local_tracks` to best match `mb_tracks` by track duration (`length_ms`).
pub fn auto_align_by_duration(local_tracks: &[&Track], mb_tracks: &[MbTrackEntry]) -> Vec<u64> {
    let mut remaining: Vec<&Track> = local_tracks.to_vec();
    let mut ordered_ids = Vec::with_capacity(local_tracks.len());

    for mb in mb_tracks {
        if remaining.is_empty() {
            break;
        }
        let target_ms = mb.length_ms.unwrap_or(0);
        if target_ms == 0 {
            let next = remaining.remove(0);
            ordered_ids.push(next.id);
            continue;
        }
        let mut best_idx = 0usize;
        let mut best_diff = u64::MAX;
        for (i, tr) in remaining.iter().enumerate() {
            let local_ms = tr.properties.duration_secs * 1000;
            let diff = local_ms.abs_diff(target_ms);
            if diff < best_diff {
                best_diff = diff;
                best_idx = i;
            }
        }
        let chosen = remaining.remove(best_idx);
        ordered_ids.push(chosen.id);
    }

    for tr in remaining {
        ordered_ids.push(tr.id);
    }
    ordered_ids
}

/// Orders `local_tracks` to best match `mb_tracks` by title similarity (Levenshtein edit distance).
pub fn auto_align_by_title(local_tracks: &[&Track], mb_tracks: &[MbTrackEntry]) -> Vec<u64> {
    let mut remaining: Vec<(u64, Vec<char>)> = local_tracks
        .iter()
        .map(|tr| {
            let local_norm = tr.current_tags.title.trim();
            let chars: Vec<char> = if local_norm.is_empty() {
                tr.file_name.chars().flat_map(|c| c.to_lowercase()).collect()
            } else {
                local_norm.chars().flat_map(|c| c.to_lowercase()).collect()
            };
            (tr.id, chars)
        })
        .collect();
    let mut ordered_ids = Vec::with_capacity(local_tracks.len());
    let mut prev = Vec::new();
    let mut curr = Vec::new();

    for mb in mb_tracks {
        if remaining.is_empty() {
            break;
        }
        let target_chars: Vec<char> = mb
            .title
            .trim()
            .chars()
            .flat_map(|c| c.to_lowercase())
            .collect();
        if target_chars.is_empty() {
            let (id, _) = remaining.remove(0);
            ordered_ids.push(id);
            continue;
        }
        let mut best_idx = 0usize;
        let mut best_dist = usize::MAX;
        for (i, (_, candidate_chars)) in remaining.iter().enumerate() {
            let dist =
                levenshtein_chars_with_bufs(candidate_chars, &target_chars, &mut prev, &mut curr);
            if dist < best_dist {
                best_dist = dist;
                best_idx = i;
            }
        }
        let (chosen_id, _) = remaining.remove(best_idx);
        ordered_ids.push(chosen_id);
    }

    for (id, _) in remaining {
        ordered_ids.push(id);
    }
    ordered_ids
}

/// Applies a fetched online release and optional cover art onto local tracks aligned by `slot_ids`.
#[allow(clippy::too_many_arguments)]
pub fn apply_online_release_to_tracks(
    tracks: &mut [Track],
    track_index_by_id: &HashMap<u64, usize>,
    slot_ids: &[Option<u64>],
    detail: &MbReleaseDetail,
    covers: &[CoverArt],
    track_offset: usize,
    fields: &OnlineImportFields,
    apply_cover: bool,
    cover_only_mode: bool,
) -> usize {
    let mut updated = 0usize;

    for (pos, track_opt) in slot_ids.iter().enumerate() {
        let Some(track_id) = track_opt else {
            continue;
        };
        let Some(&idx) = track_index_by_id.get(track_id) else {
            continue;
        };
        let tr = &mut tracks[idx];
        if !cover_only_mode {
            if fields.album {
                tr.current_tags.album = detail.title.clone();
            }
            if fields.album_artist {
                tr.current_tags.album_artist = detail.artist.clone();
            }
            if fields.year && !detail.year.is_empty() {
                tr.current_tags.year = detail.year.clone();
            }
            if fields.disc {
                tr.current_tags.disc_total = detail.disc_total.to_string();
            }
            if fields.genre && !detail.genre.is_empty() {
                tr.current_tags.genre = detail.genre.clone();
            }
            if fields.label_catno {
                if !detail.label.is_empty() {
                    tr.current_tags.set_any("PUBLISHER", detail.label.clone());
                }
                if !detail.catalog_no.is_empty() {
                    tr.current_tags
                        .set_any("CATALOGNUMBER", detail.catalog_no.clone());
                }
            }
            if fields.release_meta {
                if !detail.barcode.is_empty() {
                    tr.current_tags.set_any("BARCODE", detail.barcode.clone());
                }
                if !detail.country.is_empty() {
                    tr.current_tags
                        .set_any("RELEASECOUNTRY", detail.country.clone());
                }
                if !detail.release_type.is_empty() {
                    tr.current_tags
                        .set_any("RELEASETYPE", detail.release_type.clone());
                }
            }
            if fields.ids_and_isrc {
                if !detail.mb_album_id.is_empty() {
                    tr.current_tags
                        .set_any("MUSICBRAINZ_ALBUMID", detail.mb_album_id.clone());
                }
                if !detail.mb_artist_id.is_empty() {
                    tr.current_tags
                        .set_any("MUSICBRAINZ_ARTISTID", detail.mb_artist_id.clone());
                }
                if !detail.release_group_id.is_empty() {
                    tr.current_tags.set_any(
                        "MUSICBRAINZ_RELEASEGROUPID",
                        detail.release_group_id.clone(),
                    );
                }
                for (cred_key, cred_val) in &detail.credits {
                    tr.current_tags.set_any(cred_key, cred_val.clone());
                }
            }

            if let Some(mb_tr) = detail.tracks.get(pos + track_offset) {
                if fields.title {
                    tr.current_tags.title = mb_tr.title.clone();
                }
                if fields.artist {
                    tr.current_tags.artist = mb_tr.artist.clone();
                }
                if fields.track {
                    tr.current_tags.track = format!("{:02}", mb_tr.position);
                    tr.current_tags.track_total = format!("{:02}", mb_tr.total_in_disc);
                }
                if fields.disc {
                    tr.current_tags.disc = mb_tr.disc.to_string();
                }
                if fields.ids_and_isrc {
                    if !mb_tr.track_mbid.is_empty() {
                        tr.current_tags
                            .set_any("MUSICBRAINZ_TRACKID", mb_tr.track_mbid.clone());
                    }
                    if !mb_tr.isrc.is_empty() {
                        tr.current_tags.set_any("ISRC", mb_tr.isrc.clone());
                    }
                }
            }
        }
        if (apply_cover || cover_only_mode) && !covers.is_empty() {
            tr.cover_edit = CoverEdit::Modified(covers.to_vec());
        }
        updated += 1;
    }

    updated
}

