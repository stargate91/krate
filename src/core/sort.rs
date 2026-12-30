use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::core::model::{FieldKey, Track};
use crate::core::pattern::{
    CompiledTemplate, EvalState, compile_cached, eval_track_template_reusing,
    format_track_template,
};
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

    let cmp_str = |x: &str, y: &str| {
        if natural_sort {
            cmp_natural_ci(x, y)
        } else {
            cmp_ignore_case(x, y)
        }
    };

    if !has_pattern_spec {
        let has_track_col = sort_stack.iter().any(|s| s.builtin == Some(ColumnId::Track));
        if !has_track_col {
            indices.sort_by(|&a, &b| {
                compare_tracks_multi_with_options(
                    &tracks[a],
                    &tracks[b],
                    sort_stack,
                    column_defs,
                    natural_sort,
                )
            });
            return;
        }
        // Precompute leading numeric track numbers once O(N) instead of O(N log N).
        let mut keyed: Vec<(usize, Option<u32>)> = indices
            .iter()
            .map(|&idx| (idx, parse_leading_num(&tracks[idx].current_tags.track)))
            .collect();
        keyed.sort_by(|&(idx_a, na), &(idx_b, nb)| {
            let a = &tracks[idx_a];
            let b = &tracks[idx_b];
            for spec in sort_stack {
                let ord = match spec.builtin {
                    Some(ColumnId::Track) => match (na, nb) {
                        (Some(x), Some(y)) => x.cmp(&y),
                        (Some(_), None) => Ordering::Less,
                        (None, Some(_)) => Ordering::Greater,
                        (None, None) => a.current_tags.track.cmp(&b.current_tags.track),
                    },
                    Some(col_id) => compare_builtin_column_opts(a, b, col_id, natural_sort),
                    None => Ordering::Equal,
                };
                if ord != Ordering::Equal {
                    return if spec.ascending { ord } else { ord.reverse() };
                }
            }
            cmp_str(&a.file_name, &b.file_name)
        });
        for (dst, (idx, _)) in indices.iter_mut().zip(keyed) {
            *dst = idx;
        }
        return;
    }

    // Schwartzian transform: compile templates once, reuse EvalState, and precompute numeric keys O(N).
    enum SortKey {
        None,
        Text(String),
        Num(Option<u32>, String),
    }

    let patterns: Vec<Option<std::sync::Arc<CompiledTemplate>>> = sort_stack
        .iter()
        .map(|spec| {
            if spec.builtin.is_some() && spec.sort_pattern.is_none() {
                None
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
                Some(compile_cached(pat))
            }
        })
        .collect();

    let mut eval_state = EvalState::default();
    let mut keyed: Vec<(usize, Vec<SortKey>)> = indices
        .iter()
        .map(|&track_idx| {
            let tr = &tracks[track_idx];
            let vals = patterns
                .iter()
                .zip(sort_stack.iter())
                .map(|(tpl_opt, spec)| match tpl_opt {
                    None => SortKey::None,
                    Some(tpl) => {
                        let s = eval_track_template_reusing(tpl, tr, 1, 1, false, &mut eval_state);
                        if spec.numeric {
                            let n = parse_leading_num(&s);
                            SortKey::Num(n, s)
                        } else {
                            SortKey::Text(s)
                        }
                    }
                })
                .collect();
            (track_idx, vals)
        })
        .collect();

    keyed.sort_by(|(idx_a, vals_a), (idx_b, vals_b)| {
        let a = &tracks[*idx_a];
        let b = &tracks[*idx_b];
        for (i, spec) in sort_stack.iter().enumerate() {
            let ord = if let Some(col_id) = spec.builtin
                && spec.sort_pattern.is_none()
            {
                compare_builtin_column_opts(a, b, col_id, natural_sort)
            } else {
                match (&vals_a[i], &vals_b[i]) {
                    (SortKey::Num(na, va), SortKey::Num(nb, vb)) => match (na, nb) {
                        (Some(x), Some(y)) => x.cmp(y),
                        (Some(_), None) => Ordering::Less,
                        (None, Some(_)) => Ordering::Greater,
                        (None, None) => cmp_str(va, vb),
                    },
                    (SortKey::Text(va), SortKey::Text(vb)) => cmp_str(va, vb),
                    _ => Ordering::Equal,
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

