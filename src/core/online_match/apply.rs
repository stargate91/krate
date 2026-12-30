use std::collections::HashMap;

use crate::core::model::{CoverArt, CoverEdit, Track};
use crate::core::online_types::{MbReleaseDetail, OnlineImportFields};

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
    use std::collections::HashMap;

    use super::{apply_online_release_to_tracks, grouped_release_credits};
    use crate::core::model::{AudioProperties, CoverEdit, SharedTagData, TagData, Track};
    use crate::core::online_types::{MbReleaseDetail, OnlineImportFields};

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

    #[test]
    fn selective_field_toggles_and_grouped_credits_work() {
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

