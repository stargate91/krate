use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::core::model::Track;
use crate::core::pattern::format_track_template;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NumberingOptions {
    pub enable_track: bool,
    pub start_at: u32,
    pub zero_pad: usize,
    pub auto_pad_by_total: bool,
    pub save_total: bool,
    pub reset_per_folder: bool,
    pub reset_per_disc: bool,
    pub enable_disc: bool,
    pub disc_start_at: u32,
    pub disc_zero_pad: usize,
    pub save_disc_total: bool,
    pub next_disc_on_folder: bool,
    pub next_disc_on_field: String,
    pub reset_track_on_next_disc: bool,
    pub reset_disc_on_field: String,
}

impl Default for NumberingOptions {
    fn default() -> Self {
        Self {
            enable_track: true,
            start_at: 1,
            zero_pad: 2,
            auto_pad_by_total: false,
            save_total: true,
            reset_per_folder: true,
            reset_per_disc: false,
            enable_disc: false,
            disc_start_at: 1,
            disc_zero_pad: 1,
            save_disc_total: false,
            next_disc_on_folder: false,
            next_disc_on_field: String::new(),
            reset_track_on_next_disc: true,
            reset_disc_on_field: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberingPreviewRow {
    pub track_id: u64,
    pub file_name: String,
    pub old_track: String,
    pub new_track: String,
    pub old_total: String,
    pub new_total: String,
    pub old_disc: String,
    pub new_disc: String,
    pub old_disc_total: String,
    pub new_disc_total: String,
}

fn eval_numbering_key(track: &Track, expr: &str) -> String {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains('%') || trimmed.contains('$') {
        format_track_template(track, 1, 1, trimmed, false)
    } else {
        track.current_tags.get_any(trimmed)
    }
}

pub fn preview_track_numbering(tracks: &[&Track], opts: &NumberingOptions) -> Vec<NumberingPreviewRow> {
    struct Step {
        track_num: u32,
        disc_num: u32,
        track_group: (Option<PathBuf>, String, u32),
        disc_group: String,
    }

    let mut steps = Vec::with_capacity(tracks.len());
    let mut track_totals: HashMap<(Option<PathBuf>, String, u32), u32> = HashMap::new();
    let mut disc_maxes: HashMap<String, u32> = HashMap::new();

    let mut cur_track = opts.start_at;
    let mut cur_disc = opts.disc_start_at;

    let mut prev_folder: Option<Option<PathBuf>> = None;
    let mut prev_tag_disc: Option<String> = None;
    let mut prev_next_disc_val: Option<String> = None;
    let mut prev_reset_disc_val: Option<String> = None;

    for t in tracks {
        let folder = t.path.parent().map(|p| p.to_path_buf());
        let tag_disc = t.current_tags.disc.trim().to_string();
        let next_disc_val = eval_numbering_key(t, &opts.next_disc_on_field);
        let reset_disc_val = eval_numbering_key(t, &opts.reset_disc_on_field);

        let folder_changed = prev_folder.as_ref().is_some_and(|pf| *pf != folder);
        let tag_disc_changed = prev_tag_disc.as_ref().is_some_and(|pd| *pd != tag_disc);
        let next_disc_field_changed = !opts.next_disc_on_field.trim().is_empty()
            && prev_next_disc_val.as_ref().is_some_and(|pv| *pv != next_disc_val);
        let reset_disc_field_changed = !opts.reset_disc_on_field.trim().is_empty()
            && prev_reset_disc_val.as_ref().is_some_and(|pv| *pv != reset_disc_val);

        let mut disc_advanced = false;
        let mut disc_was_reset = false;
        if opts.enable_disc {
            if reset_disc_field_changed {
                cur_disc = opts.disc_start_at;
                disc_was_reset = true;
            } else if (opts.next_disc_on_folder && folder_changed) || next_disc_field_changed {
                cur_disc += 1;
                disc_advanced = true;
            }
        }

        let mut track_reset = false;
        if (opts.reset_per_folder && folder_changed)
            || (opts.reset_per_disc && tag_disc_changed)
            || disc_was_reset
            || (opts.reset_track_on_next_disc && disc_advanced)
        {
            cur_track = opts.start_at;
            track_reset = true;
        }
        let _ = track_reset;

        let t_grp = (
            if opts.reset_per_folder {
                folder.clone()
            } else {
                None
            },
            if opts.reset_per_disc {
                tag_disc.clone()
            } else {
                String::new()
            },
            if opts.enable_disc && opts.reset_track_on_next_disc {
                cur_disc
            } else {
                0
            },
        );
        let d_grp = if opts.reset_disc_on_field.trim().is_empty() {
            String::new()
        } else {
            reset_disc_val.clone()
        };

        let t_entry = track_totals.entry(t_grp.clone()).or_insert(0);
        *t_entry += 1;
        let d_entry = disc_maxes.entry(d_grp.clone()).or_insert(0);
        if cur_disc > *d_entry {
            *d_entry = cur_disc;
        }

        steps.push(Step {
            track_num: cur_track,
            disc_num: cur_disc,
            track_group: t_grp,
            disc_group: d_grp,
        });

        cur_track += 1;
        prev_folder = Some(folder);
        prev_tag_disc = Some(tag_disc);
        prev_next_disc_val = Some(next_disc_val);
        prev_reset_disc_val = Some(reset_disc_val);
    }

    let t_pad = opts.zero_pad.max(1);
    let d_pad = opts.disc_zero_pad.max(1);

    tracks
        .iter()
        .zip(steps)
        .map(|(t, st)| {
            let grp_total = track_totals.get(&st.track_group).copied().unwrap_or(0);
            let eff_t_pad = if opts.auto_pad_by_total {
                let max_num = grp_total.max(st.track_num);
                t_pad.max(max_num.to_string().len())
            } else {
                t_pad
            };
            let new_track = if opts.enable_track {
                format!("{:0width$}", st.track_num, width = eff_t_pad)
            } else {
                t.current_tags.track.clone()
            };
            let new_total = if opts.enable_track && opts.save_total {
                format!("{grp_total:0width$}", width = eff_t_pad)
            } else {
                t.current_tags.track_total.clone()
            };
            let new_disc = if opts.enable_disc {
                format!("{:0width$}", st.disc_num, width = d_pad)
            } else {
                t.current_tags.disc.clone()
            };
            let new_disc_total = if opts.enable_disc && opts.save_disc_total {
                let d_tot = disc_maxes.get(&st.disc_group).copied().unwrap_or(1);
                format!("{d_tot:0width$}", width = d_pad)
            } else {
                t.current_tags.disc_total.clone()
            };

            NumberingPreviewRow {
                track_id: t.id,
                file_name: t.file_name.clone(),
                old_track: t.current_tags.track.clone(),
                new_track,
                old_total: t.current_tags.track_total.clone(),
                new_total,
                old_disc: t.current_tags.disc.clone(),
                new_disc,
                old_disc_total: t.current_tags.disc_total.clone(),
                new_disc_total,
            }
        })
        .collect()
}

pub fn apply_track_numbering(tracks: &mut [&mut Track], opts: &NumberingOptions) {
    let previews = {
        let refs: Vec<&Track> = tracks.iter().map(|t| &**t).collect();
        preview_track_numbering(&refs, opts)
    };
    for (track, row) in tracks.iter_mut().zip(previews) {
        if opts.enable_track {
            track.current_tags.track = row.new_track;
            if opts.save_total {
                track.current_tags.track_total = row.new_total;
            }
        }
        if opts.enable_disc {
            track.current_tags.disc = row.new_disc;
            if opts.save_disc_total {
                track.current_tags.disc_total = row.new_disc_total;
            }
        }
    }
}

