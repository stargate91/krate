use std::collections::BTreeSet;

use lofty::tag::{Accessor, ItemKey, ItemValue, Tag, TagItem, TagType};

use super::covers::cover_kind_to_lofty;
use super::mapping::{
    apply_field_or_extra, extra_name_to_item_key, item_key_to_extra_name, map_source_field,
    reverse_map_field,
};
use crate::core::model::{CoverEdit, TagData, Track};
use crate::core::settings::{FieldMappingRule, TagFamily};

pub(super) fn read_multi_joined(tag: &Tag, key: ItemKey) -> Option<String> {
    let vals: Vec<&str> = tag.get_strings(key).collect();
    if vals.is_empty() {
        None
    } else {
        Some(vals.join(r"\\"))
    }
}

pub(super) fn read_generic_tag_into(
    tag: &Tag,
    family: Option<TagFamily>,
    rules: &[FieldMappingRule],
    tags: &mut TagData,
) {
    tags.title = read_multi_joined(tag, ItemKey::TrackTitle)
        .or_else(|| tag.title().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.artist = read_multi_joined(tag, ItemKey::TrackArtist)
        .or_else(|| tag.artist().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.album = read_multi_joined(tag, ItemKey::AlbumTitle)
        .or_else(|| tag.album().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.album_artist = read_multi_joined(tag, ItemKey::AlbumArtist).unwrap_or_default();
    tags.composer = read_multi_joined(tag, ItemKey::Composer).unwrap_or_default();
    tags.year = tag
        .date()
        .map(|d| d.to_string())
        .or_else(|| {
            tag.get_string(ItemKey::RecordingDate)
                .or_else(|| tag.get_string(ItemKey::Year))
                .map(str::to_owned)
        })
        .unwrap_or_default();
    tags.track = tag.track().map(|n| n.to_string()).unwrap_or_default();
    tags.track_total = tag.track_total().map(|n| n.to_string()).unwrap_or_default();
    tags.disc = tag.disk().map(|n| n.to_string()).unwrap_or_default();
    tags.disc_total = tag.disk_total().map(|n| n.to_string()).unwrap_or_default();
    tags.genre = read_multi_joined(tag, ItemKey::Genre)
        .or_else(|| tag.genre().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.comment = read_multi_joined(tag, ItemKey::Comment)
        .or_else(|| tag.comment().map(|s| s.into_owned()))
        .unwrap_or_default();

    let tag_type = tag.tag_type();
    for item in tag.items() {
        if let Some(extra_name) = item_key_to_extra_name(item.key())
            && let Some(txt) = item.value().text().or_else(|| item.value().locator())
            && !txt.is_empty()
        {
            let target = if let Some(fam) = family {
                let raw_name = item.key().map_key(tag_type).unwrap_or(extra_name);
                if rules.iter().any(|r| {
                    r.tag_family == fam && r.source_field.eq_ignore_ascii_case(raw_name)
                }) {
                    map_source_field(fam, raw_name, rules)
                } else {
                    extra_name.to_string()
                }
            } else {
                extra_name.to_string()
            };
            apply_field_or_extra(tags, &target, vec![txt.to_string()]);
        }
    }
}

pub(super) fn parse_u32_field(value: &str) -> Result<Option<u32>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<u32>()
        .map(Some)
        .map_err(|_| format!("Invalid number: '{trimmed}'"))
}

fn apply_multi_string_field(
    tag: &mut Tag,
    key: ItemKey,
    value: &str,
    single_set: impl FnOnce(&mut Tag, String),
    remove: impl FnOnce(&mut Tag),
) {
    let parts: Vec<String> = value
        .split(r"\\")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        remove(tag);
    } else if parts.len() == 1 {
        single_set(tag, parts.into_iter().next().unwrap());
    } else {
        tag.remove_key(key);
        for part in parts {
            tag.push(TagItem::new(key, ItemValue::Text(part)));
        }
    }
}

pub(super) fn populate_generic_tag(
    tag: &mut Tag,
    track: &Track,
    family: Option<TagFamily>,
    rules: &[FieldMappingRule],
    include_pictures: bool,
) -> Result<Vec<(String, Vec<String>)>, String> {
    use lofty::picture::{MimeType, Picture};
    use lofty::tag::items::Timestamp;

    let tag_type = tag.tag_type();
    let tags = &track.current_tags;

    apply_multi_string_field(
        tag,
        ItemKey::TrackTitle,
        &tags.title,
        |t, v| t.set_title(v),
        |t| t.remove_title(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::TrackArtist,
        &tags.artist,
        |t, v| t.set_artist(v),
        |t| t.remove_artist(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::AlbumTitle,
        &tags.album,
        |t, v| t.set_album(v),
        |t| t.remove_album(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::AlbumArtist,
        &tags.album_artist,
        |t, v| {
            t.insert_text(ItemKey::AlbumArtist, v);
        },
        |t| t.remove_key(ItemKey::AlbumArtist),
    );
    apply_multi_string_field(
        tag,
        ItemKey::Composer,
        &tags.composer,
        |t, v| {
            t.insert_text(ItemKey::Composer, v);
        },
        |t| t.remove_key(ItemKey::Composer),
    );
    apply_multi_string_field(
        tag,
        ItemKey::Genre,
        &tags.genre,
        |t, v| t.set_genre(v),
        |t| t.remove_genre(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::Comment,
        &tags.comment,
        |t, v| t.set_comment(v),
        |t| t.remove_comment(),
    );

    let year_trimmed = tags.year.trim();
    if year_trimmed.is_empty() {
        tag.remove_date();
        tag.remove_key(ItemKey::Year);
        tag.remove_key(ItemKey::RecordingDate);
    } else if let Ok(ts) = year_trimmed.parse::<Timestamp>()
        && ts.year > 0
    {
        tag.set_date(ts);
    } else {
        tracing::debug!(year = %year_trimmed, "Year did not parse as Timestamp; storing as raw RecordingDate");
        tag.insert_text(ItemKey::RecordingDate, year_trimmed.to_string());
    }

    match parse_u32_field(&tags.track)? {
        Some(n) => tag.set_track(n),
        None => tag.remove_track(),
    }
    match parse_u32_field(&tags.track_total)? {
        Some(n) => tag.set_track_total(n),
        None => tag.remove_track_total(),
    }
    match parse_u32_field(&tags.disc)? {
        Some(n) => tag.set_disk(n),
        None => tag.remove_disk(),
    }
    match parse_u32_field(&tags.disc_total)? {
        Some(n) => tag.set_disk_total(n),
        None => tag.remove_disk_total(),
    }

    let mut keys_to_sync: BTreeSet<String> = track.original_tags.extra.keys().cloned().collect();
    keys_to_sync.extend(tags.extra.keys().cloned());

    let mut unmapped_custom: Vec<(String, Vec<String>)> = Vec::new();
    for key_name in keys_to_sync {
        let reverse_mapped = family.and_then(|fam| reverse_map_field(fam, &key_name, rules));
        let raw_target = reverse_mapped.unwrap_or(&key_name);
        let vals = tags.extra.get(&key_name).cloned().unwrap_or_default();

        // When an explicit FieldMappingRule picks a raw source key (e.g. Vorbis ORGANIZATION),
        // write that exact key name rather than letting lofty collapse it to another alias (e.g. LABEL).
        if reverse_mapped.is_some() && tag_type == TagType::VorbisComments {
            unmapped_custom.push((raw_target.to_string(), vals));
            continue;
        }

        if let Some(item_key) = extra_name_to_item_key(raw_target, tag_type)
            .filter(|ik| ik.map_key(tag_type).is_some() || tag_type == TagType::VorbisComments)
        {
            tag.remove_key(item_key);
            if matches!(item_key, ItemKey::Bpm | ItemKey::IntegerBpm) {
                tag.remove_key(ItemKey::Bpm);
                tag.remove_key(ItemKey::IntegerBpm);
            }
            if matches!(item_key, ItemKey::Lyrics | ItemKey::UnsyncLyrics) {
                tag.remove_key(ItemKey::Lyrics);
                tag.remove_key(ItemKey::UnsyncLyrics);
            }
            for val in &vals {
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if item_key == ItemKey::IntegerBpm {
                    let float_bpm = trimmed.parse::<f64>().map_err(|e| {
                        format!("Invalid numeric BPM '{trimmed}': {e}")
                    })?;
                    let int_bpm = float_bpm.round() as u32;
                    tag.push(TagItem::new(
                        ItemKey::IntegerBpm,
                        ItemValue::Text(int_bpm.to_string()),
                    ));
                } else {
                    tag.push(TagItem::new(item_key, ItemValue::Text(trimmed.to_string())));
                }
            }
        } else {
            unmapped_custom.push((raw_target.to_string(), vals));
        }
    }

    if include_pictures && let CoverEdit::Modified(covers) = &track.cover_edit {
        while !tag.pictures().is_empty() {
            tag.remove_picture(0);
        }
        for art in covers {
            let mut builder = Picture::unchecked(art.data.as_ref().clone())
                .pic_type(cover_kind_to_lofty(art.pic_type))
                .mime_type(MimeType::from_str(&art.mime_type));
            if !art.description.is_empty() {
                builder = builder.description(art.description.clone());
            }
            tag.push_picture(builder.build());
        }
    }

    Ok(unmapped_custom)
}

