use crate::core::model::Track;
use crate::core::online_types::MbTrackEntry;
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

#[cfg(test)]
mod tests {
    use super::{align_slots_by_duration, align_slots_by_title};
    use crate::core::model::{AudioProperties, CoverEdit, SharedTagData, TagData, Track};
    use crate::core::online_types::MbTrackEntry;

    fn mk_local(id: u64, title: &str, secs: u64) -> Track {
        Track {
            id,
            path: std::path::PathBuf::from(format!("{id}.flac")),
            file_name: format!("{id}.flac"),
            original_tags: SharedTagData::default(),
            current_tags: SharedTagData::from(TagData {
                title: title.to_string(),
                ..Default::default()
            }),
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
}

