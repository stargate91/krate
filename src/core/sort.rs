use std::cmp::Ordering;

use crate::core::model::Track;
use crate::core::pattern::format_track_template;
use crate::core::settings::{ColumnDef, ColumnId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortSpec {
    pub column: ColumnId,
    pub ascending: bool,
}

impl Default for SortSpec {
    fn default() -> Self {
        Self {
            column: ColumnId::FileName,
            ascending: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortColumnSpec {
    pub column_id: String,
    pub builtin: Option<ColumnId>,
    pub sort_pattern: Option<String>,
    pub numeric: bool,
    pub ascending: bool,
}

impl Default for SortColumnSpec {
    fn default() -> Self {
        Self {
            column_id: "builtin:FileName".to_string(),
            builtin: Some(ColumnId::FileName),
            sort_pattern: None,
            numeric: false,
            ascending: true,
        }
    }
}

/// Zero-allocation case-insensitive ordering (ASCII fast-path).
pub fn cmp_ignore_case(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        for (&ca, &cb) in a.as_bytes().iter().zip(b.as_bytes().iter()) {
            let ord = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
        }
        return a.len().cmp(&b.len());
    }

    let mut ia = a.chars().flat_map(|c| c.to_lowercase());
    let mut ib = b.chars().flat_map(|c| c.to_lowercase());
    loop {
        match (ia.next(), ib.next()) {
            (Some(ca), Some(cb)) => {
                let ord = ca.cmp(&cb);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}

pub fn cmp_natural_ci(a: &str, b: &str) -> Ordering {
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(&c) = ia.peek() {
                    if c.is_ascii_digit() {
                        na.push(c);
                        ia.next();
                    } else {
                        break;
                    }
                }
                let mut nb = String::new();
                while let Some(&c) = ib.peek() {
                    if c.is_ascii_digit() {
                        nb.push(c);
                        ib.next();
                    } else {
                        break;
                    }
                }
                let va = na.trim_start_matches('0');
                let vb = nb.trim_start_matches('0');
                let ord = va
                    .len()
                    .cmp(&vb.len())
                    .then_with(|| va.cmp(vb))
                    .then_with(|| na.len().cmp(&nb.len()));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(ca), Some(cb)) => {
                ia.next();
                ib.next();
                let ord = ca.to_lowercase().cmp(cb.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

pub(crate) fn parse_leading_num(s: &str) -> Option<u32> {
    let mut num: u32 = 0;
    let mut found = false;
    for b in s.trim().bytes() {
        if b.is_ascii_digit() {
            found = true;
            num = num.saturating_mul(10).saturating_add((b - b'0') as u32);
        } else {
            break;
        }
    }
    found.then_some(num)
}

fn compare_builtin_column_opts(
    a: &Track,
    b: &Track,
    column: ColumnId,
    natural_sort: bool,
) -> Ordering {
    let cmp_str = |x: &str, y: &str| {
        if natural_sort {
            cmp_natural_ci(x, y)
        } else {
            cmp_ignore_case(x, y)
        }
    };
    match column {
        ColumnId::Dirty => a.is_dirty().cmp(&b.is_dirty()),
        ColumnId::FileName => cmp_str(&a.file_name, &b.file_name),
        ColumnId::Title => cmp_str(&a.current_tags.title, &b.current_tags.title),
        ColumnId::Artist => cmp_str(&a.current_tags.artist, &b.current_tags.artist),
        ColumnId::Album => cmp_str(&a.current_tags.album, &b.current_tags.album),
        ColumnId::AlbumArtist => cmp_str(&a.current_tags.album_artist, &b.current_tags.album_artist),
        ColumnId::Composer => cmp_str(&a.current_tags.composer, &b.current_tags.composer),
        ColumnId::Year => a.current_tags.year.cmp(&b.current_tags.year),
        ColumnId::Track => {
            let na = parse_leading_num(&a.current_tags.track);
            let nb = parse_leading_num(&b.current_tags.track);
            match (na, nb) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => a.current_tags.track.cmp(&b.current_tags.track),
            }
        }
        ColumnId::Genre => cmp_str(&a.current_tags.genre, &b.current_tags.genre),
        ColumnId::Duration => a.properties.duration_secs.cmp(&b.properties.duration_secs),
        ColumnId::Bitrate => a.properties.bitrate_kbps.cmp(&b.properties.bitrate_kbps),
        ColumnId::Format => a.properties.format_name.cmp(&b.properties.format_name),
        ColumnId::TagTypes => a.tag_summary.cmp(&b.tag_summary),
    }
}

pub fn compare_tracks(a: &Track, b: &Track, sort: SortSpec) -> Ordering {
    let ord = compare_builtin_column_opts(a, b, sort.column, false);
    let ord = if ord == Ordering::Equal {
        cmp_ignore_case(&a.file_name, &b.file_name)
    } else {
        ord
    };
    if sort.ascending { ord } else { ord.reverse() }
}

pub fn compare_tracks_multi(
    a: &Track,
    b: &Track,
    sort_stack: &[SortColumnSpec],
    column_defs: &[ColumnDef],
) -> Ordering {
    compare_tracks_multi_with_options(a, b, sort_stack, column_defs, false)
}

pub fn compare_tracks_multi_with_options(
    a: &Track,
    b: &Track,
    sort_stack: &[SortColumnSpec],
    column_defs: &[ColumnDef],
    natural_sort: bool,
) -> Ordering {
    for spec in sort_stack {
        let ord = if let Some(col_id) = spec.builtin
            && spec.sort_pattern.is_none()
        {
            compare_builtin_column_opts(a, b, col_id, natural_sort)
        } else {
            let pat = spec.sort_pattern.as_deref().unwrap_or_else(|| {
                column_defs
                    .iter()
                    .find(|c| c.id == spec.column_id)
                    .map(|c| c.value_pattern.as_str())
                    .unwrap_or("")
            });
            let va = format_track_template(a, 1, 1, pat, false);
            let vb = format_track_template(b, 1, 1, pat, false);
            if spec.numeric {
                match (parse_leading_num(&va), parse_leading_num(&vb)) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => {
                        if natural_sort {
                            cmp_natural_ci(&va, &vb)
                        } else {
                            cmp_ignore_case(&va, &vb)
                        }
                    }
                }
            } else if natural_sort {
                cmp_natural_ci(&va, &vb)
            } else {
                cmp_ignore_case(&va, &vb)
            }
        };
        if ord != Ordering::Equal {
            return if spec.ascending { ord } else { ord.reverse() };
        }
    }
    if natural_sort {
        cmp_natural_ci(&a.file_name, &b.file_name)
    } else {
        cmp_ignore_case(&a.file_name, &b.file_name)
    }
}

