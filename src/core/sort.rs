use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::core::model::{FieldKey, Track};
use crate::core::pattern::format_track_template;
use crate::core::settings::{ColumnDef, ColumnId};
pub use crate::core::text_util::{cmp_ignore_case, cmp_natural_ci};
use crate::core::text_util::parse_leading_num;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

pub fn sort_visible_indices(
    tracks: &[Track],
    indices: &mut [usize],
    sort_stack: &[SortColumnSpec],
    column_defs: &[ColumnDef],
    natural_sort: bool,
) {
    let has_pattern_spec = sort_stack
        .iter()
        .any(|s| s.sort_pattern.is_some() || s.builtin.is_none());

    if !has_pattern_spec {
        indices.sort_by(|&a, &b| {
            compare_tracks_multi_with_options(&tracks[a], &tracks[b], sort_stack, column_defs, natural_sort)
        });
        return;
    }

    // Schwartzian transform: evaluate template sort keys once per track O(N) instead of O(N log N).
    let patterns: Vec<Option<&str>> = sort_stack
        .iter()
        .map(|spec| {
            if spec.builtin.is_some() && spec.sort_pattern.is_none() {
                None
            } else {
                Some(spec.sort_pattern.as_deref().unwrap_or_else(|| {
                    column_defs
                        .iter()
                        .find(|c| c.id == spec.column_id)
                        .map(|c| c.value_pattern.as_str())
                        .unwrap_or_else(|| {
                            tracing::warn!(column_id = %spec.column_id, "Sort column definition not found");
                            ""
                        })
                }))
            }
        })
        .collect();

    let mut keyed: Vec<(usize, Vec<Option<String>>)> = indices
        .iter()
        .map(|&track_idx| {
            let tr = &tracks[track_idx];
            let vals = patterns
                .iter()
                .map(|pat_opt| pat_opt.map(|pat| format_track_template(tr, 1, 1, pat, false)))
                .collect();
            (track_idx, vals)
        })
        .collect();

    let cmp_str = |x: &str, y: &str| {
        if natural_sort {
            cmp_natural_ci(x, y)
        } else {
            cmp_ignore_case(x, y)
        }
    };

    keyed.sort_by(|(idx_a, vals_a), (idx_b, vals_b)| {
        let a = &tracks[*idx_a];
        let b = &tracks[*idx_b];
        for (i, spec) in sort_stack.iter().enumerate() {
            let ord = if let Some(col_id) = spec.builtin
                && spec.sort_pattern.is_none()
            {
                compare_builtin_column_opts(a, b, col_id, natural_sort)
            } else {
                let va = vals_a[i].as_deref().unwrap_or("");
                let vb = vals_b[i].as_deref().unwrap_or("");
                if spec.numeric {
                    match (parse_leading_num(va), parse_leading_num(vb)) {
                        (Some(x), Some(y)) => x.cmp(&y),
                        (Some(_), None) => Ordering::Less,
                        (None, Some(_)) => Ordering::Greater,
                        (None, None) => cmp_str(va, vb),
                    }
                } else {
                    cmp_str(va, vb)
                }
            };
            if ord != Ordering::Equal {
                return if spec.ascending { ord } else { ord.reverse() };
            }
        }
        cmp_str(&a.file_name, &b.file_name)
    });

    for (dst, (track_idx, _)) in indices.iter_mut().zip(keyed) {
        *dst = track_idx;
    }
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
                    .unwrap_or_else(|| {
                        tracing::warn!(column_id = %spec.column_id, "Sort column definition not found");
                        ""
                    })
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

/// Returns true if modifying `field_upper` can change the ordering of `sort_stack`.
pub fn field_affects_sort(
    sort_stack: &[SortColumnSpec],
    column_defs: &[ColumnDef],
    field_upper: &str,
) -> bool {
    let edited_fk = FieldKey::from_name(field_upper);
    for spec in sort_stack {
        if let Some(col_id) = spec.builtin
            && spec.sort_pattern.is_none()
        {
            if col_id == ColumnId::Dirty {
                return true;
            }
            let matches_builtin = match (col_id, edited_fk) {
                (ColumnId::Title, Some(FieldKey::Title))
                | (ColumnId::Artist, Some(FieldKey::Artist))
                | (ColumnId::Album, Some(FieldKey::Album))
                | (ColumnId::AlbumArtist, Some(FieldKey::AlbumArtist))
                | (ColumnId::Composer, Some(FieldKey::Composer))
                | (ColumnId::Year, Some(FieldKey::Year))
                | (ColumnId::Track, Some(FieldKey::Track | FieldKey::TrackTotal))
                | (ColumnId::Genre, Some(FieldKey::Genre)) => true,
                _ => false,
            };
            if matches_builtin {
                return true;
            }
        } else {
            let _ = column_defs;
            return true;
        }
    }
    false
}

