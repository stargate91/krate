use std::borrow::Cow;

use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst};
use lofty::tag::{ItemKey, Tag, TagType};

use super::generic::{populate_generic_tag, read_generic_tag_into};
use super::mapping::{
    apply_field_or_extra, extra_to_mp4_fourcc, item_key_to_extra_name, map_source_field,
    mp4_fourcc_to_extra, push_extra_unique,
};
use super::write::SaveOptions;
use crate::core::model::{FieldKey, TagData, Track};
use crate::core::settings::{FieldMappingRule, TagFamily};

pub(super) fn read_ilst_into(ilst: &Ilst, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let generic = Tag::from(ilst.clone());
    read_generic_tag_into(&generic, Some(TagFamily::Mp4), rules, tags);

    for atom in ilst {
        let vals: Vec<String> = atom
            .data()
            .filter_map(|d| match d {
                AtomData::UTF8(s) | AtomData::UTF16(s) => {
                    let t = s.trim();
                    (!t.is_empty()).then(|| t.to_string())
                }
                AtomData::SignedInteger(v) => Some(v.to_string()),
                AtomData::UnsignedInteger(v) => Some(v.to_string()),
                AtomData::Bool(b) => Some(if *b { "1" } else { "0" }.to_string()),
                _ => None,
            })
            .collect();
        if vals.is_empty() {
            continue;
        }
        match atom.ident() {
            AtomIdent::Freeform { mean, name } => {
                let name_str = name.as_ref();
                let full = format!("----:{mean}:{name_str}");
                let has_rule = rules.iter().any(|r| {
                    r.tag_family == TagFamily::Mp4
                        && (r.source_field.eq_ignore_ascii_case(name_str)
                            || r.source_field.eq_ignore_ascii_case(&full))
                });
                let mapped = if rules.iter().any(|r| {
                    r.tag_family == TagFamily::Mp4 && r.source_field.eq_ignore_ascii_case(&full)
                }) {
                    map_source_field(TagFamily::Mp4, &full, rules)
                } else {
                    map_source_field(TagFamily::Mp4, name_str, rules)
                };
                if has_rule {
                    apply_field_or_extra(tags, &mapped, vals);
                    continue;
                }
                let known = ItemKey::from_key(TagType::Mp4Ilst, &full)
                    .and_then(item_key_to_extra_name)
                    .or_else(|| {
                        ItemKey::from_key(TagType::Mp4Ilst, name_str)
                            .and_then(item_key_to_extra_name)
                    });
                if known.is_none() && FieldKey::from_name(name_str).is_none() {
                    for v in vals {
                        push_extra_unique(tags, &mapped, &v);
                    }
                }
            }
            AtomIdent::Fourcc(fourcc) => {
                if let Ok(code) = std::str::from_utf8(fourcc.as_slice()) {
                    if let Some(rule) = rules.iter().find(|r| {
                        r.tag_family == TagFamily::Mp4 && r.source_field.eq_ignore_ascii_case(code)
                    }) {
                        apply_field_or_extra(tags, &rule.target_field.to_ascii_uppercase(), vals);
                    } else if let Some(extra_key) = mp4_fourcc_to_extra(code) {
                        for v in vals {
                            push_extra_unique(tags, extra_key, &v);
                        }
                    }
                }
            }
        }
    }

    generic.pictures().len()
}

pub(super) fn build_updated_ilst(
    existing: Option<Ilst>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<Ilst, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Mp4Ilst));
    let custom =
        populate_generic_tag(&mut tag, track, Some(TagFamily::Mp4), &opts.field_mappings, true)?;
    let mut ilst = Ilst::from(tag);

    for (raw_key, vals) in custom {
        let key_name = raw_key.trim();
        if key_name.is_empty() {
            continue;
        }
        if let Some((fourcc, is_bool)) = extra_to_mp4_fourcc(key_name) {
            let ident = AtomIdent::Fourcc(fourcc);
            let _ = ilst.remove(&ident);
            if let Some(first) = vals.iter().map(|s| s.trim()).find(|s| !s.is_empty()) {
                let data = if is_bool {
                    let b = first == "1"
                        || first.eq_ignore_ascii_case("true")
                        || first.eq_ignore_ascii_case("yes");
                    AtomData::Bool(b)
                } else if let Ok(n) = first.parse::<u32>() {
                    AtomData::UnsignedInteger(n)
                } else {
                    AtomData::UTF8(first.to_string())
                };
                ilst.insert(Atom::new(ident, data));
            }
            continue;
        }
        let ident = AtomIdent::Freeform {
            mean: Cow::Borrowed("com.apple.iTunes"),
            name: Cow::Owned(key_name.to_ascii_uppercase()),
        };
        let _ = ilst.remove(&ident);
        for val in vals {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                ilst.insert(Atom::new(
                    ident.clone(),
                    AtomData::UTF8(trimmed.to_string()),
                ));
            }
        }
    }

    Ok(ilst)
}

