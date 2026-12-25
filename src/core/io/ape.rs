use lofty::ape::{ApeItem, ApeTag};
use lofty::tag::{ItemKey, ItemValue, Tag, TagType};

use super::generic::{populate_generic_tag, read_generic_tag_into};
use super::mapping::{apply_field_or_extra, item_key_to_extra_name, map_source_field, push_extra_unique};
use super::write::SaveOptions;
use crate::core::model::{TagData, Track};
use crate::core::settings::{FieldMappingRule, TagFamily};

fn is_standard_ape_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_uppercase().as_str(),
        "TITLE"
            | "ARTIST"
            | "ALBUM"
            | "ALBUM ARTIST"
            | "ALBUMARTIST"
            | "COMPOSER"
            | "YEAR"
            | "DATE"
            | "TRACK"
            | "DISC"
            | "GENRE"
            | "COMMENT"
            | "COVER ART (FRONT)"
            | "COVER ART (BACK)"
    )
}

pub(super) fn read_ape_into(ape: &ApeTag, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let pic_count = ape
        .into_iter()
        .filter(|item| {
            matches!(item.value(), ItemValue::Binary(_))
                || item.key().trim().to_ascii_lowercase().starts_with("cover art")
        })
        .count();
    let generic = if pic_count == 0 {
        Tag::from(ape.clone())
    } else {
        let mut stripped = ApeTag::new();
        for item in ape {
            if !matches!(item.value(), ItemValue::Binary(_)) {
                stripped.insert(item.clone());
            }
        }
        Tag::from(stripped)
    };
    read_generic_tag_into(&generic, Some(TagFamily::Ape), rules, tags);

    for item in ape {
        let key = item.key().trim();
        if key.is_empty() {
            continue;
        }
        let Some(txt) = item.value().text().or_else(|| item.value().locator()) else {
            continue;
        };
        let vals: Vec<String> = txt
            .split('\0')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if vals.is_empty() {
            continue;
        }
        let has_rule = rules
            .iter()
            .any(|r| r.tag_family == TagFamily::Ape && r.source_field.eq_ignore_ascii_case(key));
        let mapped = map_source_field(TagFamily::Ape, key, rules);
        if has_rule {
            apply_field_or_extra(tags, &mapped, vals);
            continue;
        }
        if is_standard_ape_key(key) {
            continue;
        }
        let known = ItemKey::from_key(TagType::Ape, key).and_then(item_key_to_extra_name);
        if known.is_none() {
            for v in vals {
                push_extra_unique(tags, &mapped, &v);
            }
        }
    }

    pic_count
}

pub(super) fn build_updated_ape(
    existing: Option<ApeTag>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<ApeTag, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Ape));
    let custom =
        populate_generic_tag(&mut tag, track, Some(TagFamily::Ape), &opts.field_mappings, true)?;
    let mut ape = ApeTag::from(tag);

    for (raw_key, vals) in custom {
        let key_upper = raw_key.trim().to_ascii_uppercase();
        if key_upper.is_empty() {
            continue;
        }
        ape.remove(&key_upper);
        let cleaned: Vec<&str> = vals.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
        if !cleaned.is_empty() {
            let item = ApeItem::new(key_upper.clone(), ItemValue::Text(cleaned.join("\0")))
                .map_err(|e| format!("Invalid APEv2 field '{key_upper}': {e}"))?;
            ape.insert(item);
        }
    }

    Ok(ape)
}

