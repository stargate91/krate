use lofty::ogg::{OggPictureStorage, tag::VorbisComments};
use lofty::tag::{ItemKey, Tag, TagType};

use super::generic::{populate_generic_tag, read_generic_tag_into};
use super::mapping::{apply_field_or_extra, item_key_to_extra_name, map_source_field, push_extra_unique};
use super::write::SaveOptions;
use crate::core::model::{TagData, Track};
use crate::core::settings::{FieldMappingRule, TagFamily};

fn is_standard_vorbis_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_uppercase().as_str(),
        "TITLE"
            | "ARTIST"
            | "ALBUM"
            | "ALBUMARTIST"
            | "ALBUM ARTIST"
            | "COMPOSER"
            | "DATE"
            | "YEAR"
            | "TRACKNUMBER"
            | "TRACKNUM"
            | "TRACKTOTAL"
            | "TOTALTRACKS"
            | "DISCNUMBER"
            | "DISCTOTAL"
            | "TOTALDISCS"
            | "GENRE"
            | "COMMENT"
            | "METADATA_BLOCK_PICTURE"
            | "COVERART"
    )
}

pub(super) fn read_vorbis_into(
    vc: &VorbisComments,
    rules: &[FieldMappingRule],
    tags: &mut TagData,
) -> usize {
    let pic_count = vc.pictures().len();
    let generic = if pic_count == 0 {
        Tag::from(vc.clone())
    } else {
        let mut stripped = VorbisComments::new();
        for (k, v) in vc.items() {
            stripped.push(k.to_string(), v.to_string());
        }
        Tag::from(stripped)
    };
    read_generic_tag_into(&generic, Some(TagFamily::Vorbis), rules, tags);

    for (k, v) in vc.items() {
        let trimmed_k = k.trim();
        if trimmed_k.is_empty() || v.trim().is_empty() {
            continue;
        }
        let mapped = map_source_field(TagFamily::Vorbis, trimmed_k, rules);
        let has_rule = rules.iter().any(|r| {
            r.tag_family == TagFamily::Vorbis && r.source_field.eq_ignore_ascii_case(trimmed_k)
        });
        if has_rule {
            apply_field_or_extra(tags, &mapped, vec![v.to_string()]);
            continue;
        }
        if is_standard_vorbis_key(trimmed_k) {
            continue;
        }
        let known = ItemKey::from_key(TagType::VorbisComments, trimmed_k)
            .and_then(item_key_to_extra_name);
        if known.is_none() {
            push_extra_unique(tags, &mapped, v);
        }
    }

    pic_count
}

pub(super) fn build_updated_vorbis(
    existing: Option<VorbisComments>,
    track: &Track,
    opts: &SaveOptions,
    include_pictures: bool,
) -> Result<VorbisComments, String> {
    let mut tag = existing
        .map(Tag::from)
        .unwrap_or_else(|| Tag::new(TagType::VorbisComments));
    let custom = populate_generic_tag(
        &mut tag,
        track,
        Some(TagFamily::Vorbis),
        &opts.field_mappings,
        include_pictures,
    )?;
    let mut vc = VorbisComments::from(tag);

    for (raw_key, vals) in custom {
        let key_upper = raw_key.trim().to_ascii_uppercase();
        if key_upper.is_empty() {
            continue;
        }
        // Case-insensitive remove via insert + remove
        vc.insert(key_upper.clone(), String::new());
        let _ = vc.remove(&key_upper);
        for val in vals {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                vc.push(key_upper.clone(), trimmed.to_string());
            }
        }
    }

    Ok(vc)
}

