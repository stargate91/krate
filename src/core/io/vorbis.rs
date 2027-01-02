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
    )
}

pub(super) fn read_vorbis_into(
    vc: &VorbisComments,
    rules: &[FieldMappingRule],
    tags: &mut TagData,
) -> usize {
    let pic_count = vc.pictures().len();
    let has_rule_for = |key: &str| {
        let k = key.trim();
        rules.iter().any(|r| {
            r.tag_family == TagFamily::Vorbis && r.source_field.eq_ignore_ascii_case(k)
        })
    };
    let has_any_mapped_item = vc.items().any(|(k, _)| has_rule_for(k));
    let generic = if pic_count == 0 && !has_any_mapped_item {
        Tag::from(vc.clone())
    } else {
        let mut stripped = VorbisComments::new();
        for (k, v) in vc.items() {
            // Skip rule-mapped source keys so lofty does not also populate an aliased key (e.g. ORGANIZATION -> LABEL).
            if has_rule_for(k) {
                continue;
            }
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
        if has_rule_for(trimmed_k) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{AudioProperties, CoverEdit, SharedTagData};
    use crate::core::settings::default_field_mappings;
    use std::path::PathBuf;

    fn make_track_with_tags(tags: TagData) -> Track {
        Track {
            id: 1,
            path: PathBuf::from("test.flac"),
            file_name: "test.flac".to_string(),
            original_tags: SharedTagData::from(tags.clone()),
            current_tags: SharedTagData::from(tags),
            original_has_cover: false,
            original_cover_count: 0,
            cover_edit: CoverEdit::Unchanged { cover_count: 0 },
            properties: AudioProperties::default(),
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
    fn default_vorbis_mapping_maps_organization_to_publisher_without_label_leak() {
        let rules = default_field_mappings();
        let mut vc = VorbisComments::new();
        vc.push("DATE".to_string(), "2015".to_string());
        vc.push("TRACKNUMBER".to_string(), "1".to_string());
        vc.push("ORGANIZATION".to_string(), "Monstercat".to_string());
        vc.push("LABEL".to_string(), "Indie".to_string());

        let mut tags = TagData::default();
        read_vorbis_into(&vc, &rules, &mut tags);
        assert_eq!(tags.year, "2015");
        assert_eq!(tags.track, "1");
        assert_eq!(tags.get_any("PUBLISHER"), "Monstercat");
        assert_eq!(tags.get_any("LABEL"), "Indie");

        let mut tr = make_track_with_tags(tags);
        tr.current_tags
            .set_any("PUBLISHER", "Monstercat Silk".to_string());
        let opts = SaveOptions {
            field_mappings: rules,
            ..Default::default()
        };
        let updated = build_updated_vorbis(Some(vc), &tr, &opts, false).unwrap();
        let orgs: Vec<&str> = updated
            .items()
            .filter(|(k, _)| k.eq_ignore_ascii_case("ORGANIZATION"))
            .map(|(_, v)| v)
            .collect();
        let pubs: Vec<&str> = updated
            .items()
            .filter(|(k, _)| k.eq_ignore_ascii_case("PUBLISHER"))
            .map(|(_, v)| v)
            .collect();
        let labels: Vec<&str> = updated
            .items()
            .filter(|(k, _)| k.eq_ignore_ascii_case("LABEL"))
            .map(|(_, v)| v)
            .collect();
        assert_eq!(orgs, vec!["Monstercat Silk"]);
        assert!(pubs.is_empty());
        assert_eq!(labels, vec!["Indie"]);
    }
}
