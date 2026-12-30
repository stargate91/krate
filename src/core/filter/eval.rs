use std::cmp::Ordering;

use crate::core::model::{FieldKey, Track};
use crate::core::pattern::format_track_template;
use crate::core::text_util::{
    cmp_ignore_case, contains_ignore_case, eq_ignore_case, parse_leading_num,
};

use super::{CmpOp, FilterExpr, FilterField};

impl FilterField {
    fn eval_owned(&self, track: &Track) -> Option<String> {
        match self {
            FilterField::Dynamic(name) => Some(track.current_tags.get_field_with_aliases(name)),
            FilterField::Script(tpl) => Some(format_track_template(track, 1, 1, tpl, false)),
            _ => None,
        }
    }

    fn text_value<'a>(&self, track: &'a Track) -> Option<&'a str> {
        match self {
            FilterField::Tag(k) => Some(track.current_tags.get(*k)),
            FilterField::FileName => Some(&track.file_name),
            FilterField::Extension => track.path.extension().and_then(|e| e.to_str()),
            FilterField::Directory => track
                .path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str()),
            FilterField::TagTypes => Some(&track.tag_summary),
            FilterField::Dirty => Some(if track.is_dirty() { "true" } else { "false" }),
            FilterField::Cover => Some(if track.cover_edit.has_cover() {
                "yes"
            } else {
                "no"
            }),
            FilterField::AllFields
            | FilterField::Bitrate
            | FilterField::SampleRate
            | FilterField::Duration
            | FilterField::FileSize
            | FilterField::FileSizeKb
            | FilterField::FileSizeMb
            | FilterField::Dynamic(_)
            | FilterField::Script(_) => None,
        }
    }

    fn numeric_value(&self, track: &Track) -> Option<i64> {
        match self {
            FilterField::Bitrate => track.properties.bitrate_kbps.map(|v| v as i64),
            FilterField::SampleRate => track.properties.sample_rate_hz.map(|v| v as i64),
            FilterField::Duration => Some(track.properties.duration_secs as i64),
            FilterField::FileSize => Some(track.file_size_bytes as i64),
            FilterField::FileSizeKb => Some((track.file_size_bytes / 1024) as i64),
            FilterField::FileSizeMb => Some((track.file_size_bytes / (1024 * 1024)) as i64),
            FilterField::Cover => Some(track.cover_edit.cover_count() as i64),
            FilterField::Tag(k) => parse_leading_num(track.current_tags.get(*k)).map(|n| n as i64),
            FilterField::Dynamic(name) => {
                parse_leading_num(&track.current_tags.get_field_with_aliases(name)).map(|n| n as i64)
            }
            FilterField::Script(tpl) => {
                let s = format_track_template(track, 1, 1, tpl, false);
                s.trim()
                    .parse::<i64>()
                    .ok()
                    .or_else(|| parse_leading_num(&s).map(|n| n as i64))
            }
            _ => None,
        }
    }

    fn is_present(&self, track: &Track) -> bool {
        match self {
            FilterField::AllFields => {
                FieldKey::ALL
                    .iter()
                    .any(|&k| !track.current_tags.get(k).trim().is_empty())
                    || track
                        .current_tags
                        .extra
                        .values()
                        .any(|vals| vals.iter().any(|v| !v.trim().is_empty()))
            }
            FilterField::Cover => track.cover_edit.has_cover(),
            FilterField::Dirty => track.is_dirty(),
            FilterField::Bitrate => track.properties.bitrate_kbps.is_some(),
            FilterField::SampleRate => track.properties.sample_rate_hz.is_some(),
            FilterField::Duration => track.properties.duration_secs > 0,
            FilterField::FileSize | FilterField::FileSizeKb | FilterField::FileSizeMb => {
                track.file_size_bytes > 0
            }
            FilterField::Dynamic(name) => !track
                .current_tags
                .get_field_with_aliases(name)
                .trim()
                .is_empty(),
            FilterField::Script(tpl) => !format_track_template(track, 1, 1, tpl, false)
                .trim()
                .is_empty(),
            _ => self
                .text_value(track)
                .is_some_and(|s| !s.trim().is_empty()),
        }
    }
}

impl FilterExpr {
    pub(super) fn eval(&self, track: &Track) -> bool {
        match self {
            FilterExpr::True => true,
            FilterExpr::AnyText(needle) => contains_any_field(track, needle),
            FilterExpr::Has {
                field,
                needle_lower,
            } => {
                if *field == FilterField::AllFields {
                    return contains_any_field(track, needle_lower);
                }
                if *field == FilterField::Dirty {
                    return match needle_lower.as_str() {
                        "true" | "1" | "yes" => track.is_dirty(),
                        "false" | "0" | "no" => !track.is_dirty(),
                        _ => true,
                    };
                }
                if *field == FilterField::Cover {
                    return match needle_lower.as_str() {
                        "yes" | "true" | "1" => track.cover_edit.has_cover(),
                        "no" | "false" | "0" => !track.cover_edit.has_cover(),
                        _ => track
                            .cover_edit
                            .cover_count()
                            .to_string()
                            .contains(needle_lower.as_str()),
                    };
                }
                if let Some(txt) = field.text_value(track) {
                    contains_ignore_case(txt, needle_lower)
                } else if let Some(owned) = field.eval_owned(track) {
                    contains_ignore_case(&owned, needle_lower)
                } else if let Some(num) = field.numeric_value(track) {
                    num.to_string().contains(needle_lower.as_str())
                } else {
                    false
                }
            }
            FilterExpr::Is { field, exact_lower } => {
                if *field == FilterField::AllFields {
                    return FieldKey::ALL
                        .iter()
                        .any(|&k| eq_ignore_case(track.current_tags.get(k), exact_lower))
                        || eq_ignore_case(&track.file_name, exact_lower)
                        || track
                            .current_tags
                            .extra
                            .values()
                            .any(|vals| vals.iter().any(|v| eq_ignore_case(v, exact_lower)));
                }
                if *field == FilterField::Dirty {
                    return match exact_lower.as_str() {
                        "true" | "1" | "yes" => track.is_dirty(),
                        "false" | "0" | "no" => !track.is_dirty(),
                        _ => false,
                    };
                }
                if *field == FilterField::Cover {
                    return match exact_lower.as_str() {
                        "yes" | "true" | "1" => track.cover_edit.has_cover(),
                        "no" | "false" | "0" => !track.cover_edit.has_cover(),
                        _ => exact_lower
                            .parse::<usize>()
                            .is_ok_and(|n| n == track.cover_edit.cover_count()),
                    };
                }
                if let Some(txt) = field.text_value(track) {
                    eq_ignore_case(txt, exact_lower)
                } else if let Some(owned) = field.eval_owned(track) {
                    eq_ignore_case(&owned, exact_lower)
                } else if let Some(num) = field.numeric_value(track) {
                    exact_lower.parse::<i64>().is_ok_and(|v| v == num)
                } else {
                    false
                }
            }
            FilterExpr::Matches { field, regex } => {
                if *field == FilterField::AllFields {
                    return regex.is_match(&track.file_name)
                        || FieldKey::ALL
                            .iter()
                            .any(|&k| regex.is_match(track.current_tags.get(k)))
                        || track
                            .current_tags
                            .extra
                            .values()
                            .any(|vals| vals.iter().any(|v| regex.is_match(v)));
                }
                if let Some(txt) = field.text_value(track) {
                    regex.is_match(txt)
                } else if let Some(owned) = field.eval_owned(track) {
                    regex.is_match(&owned)
                } else if let Some(num) = field.numeric_value(track) {
                    regex.is_match(&num.to_string())
                } else {
                    false
                }
            }
            FilterExpr::Compare { field, op, value } => {
                let Some(num) = field.numeric_value(track) else {
                    return false;
                };
                match op {
                    CmpOp::Greater => num > *value,
                    CmpOp::GreaterEq => num >= *value,
                    CmpOp::Less => num < *value,
                    CmpOp::LessEq => num <= *value,
                    CmpOp::Eq => num == *value,
                }
            }
            FilterExpr::CompareText { field, op, value } => {
                let owned_val;
                let txt = if let Some(t) = field.text_value(track) {
                    t
                } else if let Some(o) = field.eval_owned(track) {
                    owned_val = o;
                    &owned_val
                } else {
                    return false;
                };
                let ord = cmp_ignore_case(txt, value);
                match op {
                    CmpOp::Greater => ord == Ordering::Greater,
                    CmpOp::GreaterEq => ord != Ordering::Less,
                    CmpOp::Less => ord == Ordering::Less,
                    CmpOp::LessEq => ord != Ordering::Greater,
                    CmpOp::Eq => ord == Ordering::Equal,
                }
            }
            FilterExpr::Present(field) => field.is_present(track),
            FilterExpr::BoolField { field, expected } => field.is_present(track) == *expected,
            FilterExpr::Not(inner) => !inner.eval(track),
            FilterExpr::And(a, b) => a.eval(track) && b.eval(track),
            FilterExpr::Or(a, b) => a.eval(track) || b.eval(track),
        }
    }
}

fn contains_any_field(track: &Track, needle_lower: &str) -> bool {
    let t = &track.current_tags;
    contains_ignore_case(&track.file_name, needle_lower)
        || contains_ignore_case(&t.title, needle_lower)
        || contains_ignore_case(&t.artist, needle_lower)
        || contains_ignore_case(&t.album, needle_lower)
        || contains_ignore_case(&t.album_artist, needle_lower)
        || contains_ignore_case(&t.composer, needle_lower)
        || contains_ignore_case(&t.genre, needle_lower)
        || contains_ignore_case(&t.year, needle_lower)
        || contains_ignore_case(&t.comment, needle_lower)
        || t.extra
            .values()
            .any(|vals| vals.iter().any(|v| contains_ignore_case(v, needle_lower)))
}

