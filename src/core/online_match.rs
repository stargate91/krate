use std::collections::HashMap;

use crate::core::model::{CoverArt, CoverEdit, Track};
use crate::core::online_types::{MbReleaseDetail, MbTrackEntry, OnlineImportFields};
use crate::core::text_util::levenshtein_chars_with_bufs;

/// Aligns `local_tracks` into `Vec<Option<u64>>` release slots by track duration (`length_ms`),
/// leaving unmatched release positions as `None` (dummy slots) when fewer local tracks exist.
pub fn align_slots_by_duration(local_tracks: &[&Track], mb_tracks: &[MbTrackEntry]) -> Vec<Option<u64>> {
    if mb_tracks.is_empty() {
        return local_tracks.iter().map(|t| Some(t.id)).collect();
    }
    let mut slots: Vec<Option<u64>> = vec![None; mb_tracks.len()];
    let mut pairs: Vec<(u64, usize, usize)> = Vec::new();
    for (li, tr) in local_tracks.iter().enumerate() {
        let local_ms = tr.properties.duration_secs * 1000;
        for (mi, mb) in mb_tracks.iter().enumerate() {
            let cost = match mb.length_ms {
                Some(target_ms) if target_ms > 0 => local_ms.abs_diff(target_ms),
                _ => u64::MAX / 2,
            };
            pairs.push((cost, li, mi));
        }
    }
    pairs.sort_by_key(|&(cost, li, mi)| (cost, li, mi));

    let mut used_local = vec![false; local_tracks.len()];
    let mut used_mb = vec![false; mb_tracks.len()];
    for (_cost, li, mi) in pairs {
        if !used_local[li] && !used_mb[mi] {
            used_local[li] = true;
            used_mb[mi] = true;
            slots[mi] = Some(local_tracks[li].id);
        }
    }
    for (li, tr) in local_tracks.iter().enumerate() {
        if !used_local[li] {
            if let Some(empty_slot) = slots.iter_mut().find(|s| s.is_none()) {
                *empty_slot = Some(tr.id);
            } else {
                slots.push(Some(tr.id));
            }
        }
    }
    slots
}

/// Aligns `local_tracks` into `Vec<Option<u64>>` release slots by title similarity,
/// leaving unmatched release positions as `None` (dummy slots) when fewer local tracks exist.
pub fn align_slots_by_title(local_tracks: &[&Track], mb_tracks: &[MbTrackEntry]) -> Vec<Option<u64>> {
    if mb_tracks.is_empty() {
        return local_tracks.iter().map(|t| Some(t.id)).collect();
    }
    let local_chars: Vec<Vec<char>> = local_tracks
        .iter()
        .map(|tr| {
            let local_norm = tr.current_tags.title.trim();
            if local_norm.is_empty() {
                tr.file_name.chars().flat_map(|c| c.to_lowercase()).collect()
            } else {
                local_norm.chars().flat_map(|c| c.to_lowercase()).collect()
            }
        })
        .collect();
    let mb_chars: Vec<Vec<char>> = mb_tracks
        .iter()
        .map(|mb| mb.title.trim().chars().flat_map(|c| c.to_lowercase()).collect())
        .collect();

    let mut prev = Vec::new();
    let mut curr = Vec::new();
    let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
    for (li, lc) in local_chars.iter().enumerate() {
        for (mi, mc) in mb_chars.iter().enumerate() {
            let dist = if lc.is_empty() || mc.is_empty() {
                usize::MAX / 2
            } else {
                levenshtein_chars_with_bufs(lc, mc, &mut prev, &mut curr)
            };
            pairs.push((dist, li, mi));
        }
    }
    pairs.sort_by_key(|&(dist, li, mi)| (dist, li, mi));

    let mut slots: Vec<Option<u64>> = vec![None; mb_tracks.len()];
    let mut used_local = vec![false; local_tracks.len()];
    let mut used_mb = vec![false; mb_tracks.len()];
    for (_dist, li, mi) in pairs {
        if !used_local[li] && !used_mb[mi] {
            used_local[li] = true;
            used_mb[mi] = true;
            slots[mi] = Some(local_tracks[li].id);
        }
    }
    for (li, tr) in local_tracks.iter().enumerate() {
        if !used_local[li] {
            if let Some(empty_slot) = slots.iter_mut().find(|s| s.is_none()) {
                *empty_slot = Some(tr.id);
            } else {
                slots.push(Some(tr.id));
            }
        }
    }
    slots
}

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

/// Groups `detail.credits` by field key in insertion order, joining multiple distinct values
/// with `\\` and omitting `WWW` when `detail.release_url` already carries the release URL.
pub fn grouped_release_credits(detail: &MbReleaseDetail) -> Vec<(String, String)> {
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    for (raw_k, raw_v) in &detail.credits {
        let key = raw_k.trim();
        let val = raw_v.trim();
        if key.is_empty() || val.is_empty() {
            continue;
        }
        if key.eq_ignore_ascii_case("WWW") && !detail.release_url.trim().is_empty() {
            continue;
        }
        if let Some((_, vals)) = grouped.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            if !vals.iter().any(|existing| existing == val) {
                vals.push(val.to_string());
            }
        } else {
            grouped.push((key.to_string(), vec![val.to_string()]));
        }
    }
    grouped
        .into_iter()
        .map(|(k, vals)| (k, vals.join(r"\\")))
        .collect()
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
    let grouped_credits = grouped_release_credits(detail);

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
            if fields.release_time && !detail.release_date.is_empty() {
                tr.current_tags
                    .set_any("RELEASETIME", detail.release_date.clone());
            }
            if fields.disc {
                tr.current_tags.disc_total = detail.disc_total.to_string();
            }
            if fields.genre && !detail.genre.is_empty() {
                tr.current_tags.genre = detail.genre.clone();
            }
            if fields.publisher && !detail.label.is_empty() {
                tr.current_tags.set_any("PUBLISHER", detail.label.clone());
            }
            if fields.catalog_number && !detail.catalog_no.is_empty() {
                tr.current_tags
                    .set_any("CATALOGNUMBER", detail.catalog_no.clone());
            }
            if fields.barcode && !detail.barcode.is_empty() {
                tr.current_tags.set_any("BARCODE", detail.barcode.clone());
            }
            if fields.country && !detail.country.is_empty() {
                tr.current_tags
                    .set_any("RELEASECOUNTRY", detail.country.clone());
            }
            if fields.release_type && !detail.release_type.is_empty() {
                tr.current_tags
                    .set_any("RELEASETYPE", detail.release_type.clone());
            }
            if fields.discogs_release_id && !detail.discogs_release_id.is_empty() {
                tr.current_tags
                    .set_any("DISCOGS_RELEASE_ID", detail.discogs_release_id.clone());
            }
            if fields.release_url && !detail.release_url.is_empty() {
                let url_key = if detail.discogs_release_id.is_empty() {
                    "WWW"
                } else {
                    "DISCOGS_URL"
                };
                tr.current_tags.set_any(url_key, detail.release_url.clone());
            }
            if fields.mb_album_id && !detail.mb_album_id.is_empty() {
                tr.current_tags
                    .set_any("MUSICBRAINZ_ALBUMID", detail.mb_album_id.clone());
            }
            if fields.mb_artist_id && !detail.mb_artist_id.is_empty() {
                tr.current_tags
                    .set_any("MUSICBRAINZ_ARTISTID", detail.mb_artist_id.clone());
            }
            if fields.mb_release_group_id && !detail.release_group_id.is_empty() {
                tr.current_tags.set_any(
                    "MUSICBRAINZ_RELEASEGROUPID",
                    detail.release_group_id.clone(),
                );
            }
            for (cred_key, cred_val) in &grouped_credits {
                if fields.is_credit_enabled(cred_key) {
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
                if fields.mb_track_id {
                    if !mb_tr.recording_id.is_empty() {
                        tr.current_tags
                            .set_any("MUSICBRAINZ_TRACKID", mb_tr.recording_id.clone());
                    }
                    if !mb_tr.track_mbid.is_empty() {
                        let key = if mb_tr.recording_id.is_empty() {
                            "MUSICBRAINZ_TRACKID"
                        } else {
                            "MUSICBRAINZ_RELEASETRACKID"
                        };
                        tr.current_tags.set_any(key, mb_tr.track_mbid.clone());
                    }
                }
                if fields.isrc && !mb_tr.isrc.is_empty() {
                    tr.current_tags.set_any("ISRC", mb_tr.isrc.clone());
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

#[cfg(test)]
mod tests {
    use super::{align_slots_by_duration, align_slots_by_title};
    use crate::core::model::{AudioProperties, CoverEdit, TagData, Track};
    use crate::core::online_types::MbTrackEntry;

    fn mk_local(id: u64, title: &str, secs: u64) -> Track {
        Track {
            id,
            path: std::path::PathBuf::from(format!("{id}.flac")),
            file_name: format!("{id}.flac"),
            original_tags: TagData::default(),
            current_tags: TagData {
                title: title.to_string(),
                ..Default::default()
            },
            properties: AudioProperties {
                duration_secs: secs,
                ..Default::default()
            },
            original_has_cover: false,
            original_cover_count: 0,
            cover_edit: CoverEdit::Unchanged { cover_count: 0 },
            tag_summary: String::new(),
            tag_read: String::new(),
            file_size_bytes: 0,
            file_mod_date: String::new(),
            file_create_date: String::new(),
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        }
    }

    fn mk_mb(pos: u32, title: &str, ms: u64) -> MbTrackEntry {
        MbTrackEntry {
            disc: 1,
            position: pos,
            total_in_disc: 5,
            title: title.to_string(),
            artist: "A".to_string(),
            length_ms: Some(ms),
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        }
    }

    #[test]
    fn sparse_align_places_tracks_into_matching_slots_with_dummy_gaps() {
        let mb = vec![
            mk_mb(1, "Alpha", 180_000),
            mk_mb(2, "Beta", 210_000),
            mk_mb(3, "Gamma", 354_000),
            mk_mb(4, "Delta", 643_000),
            mk_mb(5, "Epsilon", 304_000),
        ];
        let l1 = mk_local(10, "Delta", 643);
        let l2 = mk_local(11, "Gamma", 354);

        assert_eq!(
            align_slots_by_duration(&[&l1, &l2], &mb),
            vec![None, None, Some(11), Some(10), None]
        );
        assert_eq!(
            align_slots_by_title(&[&l1, &l2], &mb),
            vec![None, None, Some(11), Some(10), None]
        );
    }

    #[test]
    fn selective_field_toggles_and_grouped_credits_work() {
        use super::{apply_online_release_to_tracks, grouped_release_credits};
        use crate::core::online_types::{MbReleaseDetail, OnlineImportFields};
        use std::collections::HashMap;

        let detail = MbReleaseDetail {
            id: "1".into(),
            title: "Alb".into(),
            artist: "Art".into(),
            year: "2025".into(),
            release_date: "2025-06-27".into(),
            label: "Pub".into(),
            catalog_no: "CAT1".into(),
            barcode: "999".into(),
            country: "HU".into(),
            release_type: "Album".into(),
            release_url: "https://www.discogs.com/release/1".into(),
            discogs_release_id: "1".into(),
            credits: vec![
                ("PRODUCER".into(), "Alice".into()),
                ("PRODUCER".into(), "Bob".into()),
                ("MIXER".into(), "Charlie".into()),
                ("WWW".into(), "https://ignored-duplicate".into()),
            ],
            ..Default::default()
        };
        let grouped = grouped_release_credits(&detail);
        assert_eq!(
            grouped,
            vec![
                ("PRODUCER".into(), r"Alice\\Bob".into()),
                ("MIXER".into(), "Charlie".into()),
            ]
        );

        let mut fields = OnlineImportFields::default();
        fields.publisher = false;
        fields.country = false;
        fields.set_credit_enabled("MIXER", false);

        let mut tracks = vec![mk_local(1, "Orig", 120)];
        let mut idx = HashMap::new();
        idx.insert(1, 0);
        apply_online_release_to_tracks(
            &mut tracks,
            &idx,
            &[Some(1)],
            &detail,
            &[],
            0,
            &fields,
            false,
            false,
        );
        let t = &tracks[0].current_tags;
        assert_eq!(t.get_any("PUBLISHER"), "");
        assert_eq!(t.get_any("CATALOGNUMBER"), "CAT1");
        assert_eq!(t.get_any("RELEASECOUNTRY"), "");
        assert_eq!(t.get_any("BARCODE"), "999");
        assert_eq!(t.get_any("RELEASETIME"), "2025-06-27");
        assert_eq!(t.get_any("DISCOGS_RELEASE_ID"), "1");
        assert_eq!(t.get_any("DISCOGS_URL"), "https://www.discogs.com/release/1");
        assert_eq!(t.get_any("PRODUCER"), r"Alice\\Bob");
        assert_eq!(t.get_any("MIXER"), "");
    }
}

