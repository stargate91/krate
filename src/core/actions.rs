use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use regex::RegexBuilder;
use serde::{Deserialize, Serialize};

use crate::core::model::{FieldKey, Track};
use crate::core::pattern::format_tag_template;

#[derive(Debug, Clone)]
pub struct NumberingOptions {
    pub start_at: u32,
    pub zero_pad: usize,
    pub save_total: bool,
    pub reset_per_folder: bool,
    pub reset_per_disc: bool,
}

impl Default for NumberingOptions {
    fn default() -> Self {
        Self {
            start_at: 1,
            zero_pad: 2,
            save_total: true,
            reset_per_folder: true,
            reset_per_disc: false,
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
}

pub fn preview_track_numbering(tracks: &[&Track], opts: &NumberingOptions) -> Vec<NumberingPreviewRow> {
    let group_key = |t: &Track| -> (Option<PathBuf>, String) {
        let folder = if opts.reset_per_folder {
            t.path.parent().map(|p| p.to_path_buf())
        } else {
            None
        };
        let disc = if opts.reset_per_disc {
            t.current_tags.disc.trim().to_string()
        } else {
            String::new()
        };
        (folder, disc)
    };

    let mut group_totals: HashMap<(Option<PathBuf>, String), usize> = HashMap::new();
    for t in tracks {
        *group_totals.entry(group_key(t)).or_insert(0) += 1;
    }

    let mut group_counters: HashMap<(Option<PathBuf>, String), u32> = HashMap::new();
    tracks
        .iter()
        .map(|t| {
            let key = group_key(t);
            let total = group_totals.get(&key).copied().unwrap_or(0) as u32;
            let counter = group_counters.entry(key).or_insert(opts.start_at);
            let num = *counter;
            *counter += 1;

            let pad = opts.zero_pad.max(1);
            let new_track = format!("{num:0width$}", width = pad);
            let new_total = if opts.save_total {
                format!("{total:0width$}", width = pad)
            } else {
                t.current_tags.track_total.clone()
            };

            NumberingPreviewRow {
                track_id: t.id,
                file_name: t.file_name.clone(),
                old_track: t.current_tags.track.clone(),
                new_track,
                old_total: t.current_tags.track_total.clone(),
                new_total,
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
        track.current_tags.track = row.new_track;
        if opts.save_total {
            track.current_tags.track_total = row.new_total;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaseMode {
    TitleCase,
    Upper,
    Lower,
    SentenceCase,
}

impl CaseMode {
    pub fn label(self) -> &'static str {
        match self {
            CaseMode::TitleCase => "Title Case (Minden Szó Nagybetűvel)",
            CaseMode::Upper => "NAGYBETŰS (UPPERCASE)",
            CaseMode::Lower => "kisbetűs (lowercase)",
            CaseMode::SentenceCase => "Mondatkezdő nagybetű (Sentence case)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldTarget {
    AllTextFields,
    Single(FieldKey),
}

impl FieldTarget {
    pub fn fields(self) -> Vec<FieldKey> {
        match self {
            FieldTarget::AllTextFields => vec![
                FieldKey::Title,
                FieldKey::Artist,
                FieldKey::Album,
                FieldKey::AlbumArtist,
                FieldKey::Genre,
                FieldKey::Comment,
            ],
            FieldTarget::Single(k) => vec![k],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FieldTarget::AllTextFields => "Összes szöveges mező",
            FieldTarget::Single(k) => k.label(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchAction {
    ChangeCase {
        target: FieldTarget,
        mode: CaseMode,
    },
    TrimWhitespace {
        target: FieldTarget,
        collapse_inner: bool,
    },
    RegexReplace {
        target: FieldTarget,
        pattern: String,
        replacement: String,
        case_insensitive: bool,
    },
    FormatField {
        target: FieldKey,
        template: String,
        pad_track: bool,
    },
}

pub fn to_title_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut start_of_word = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if start_of_word {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
                start_of_word = false;
            } else {
                for low in ch.to_lowercase() {
                    out.push(low);
                }
            }
        } else {
            out.push(ch);
            // Keep apostrophes inside words like "Don't" lowercase after the apostrophe.
            start_of_word = !matches!(ch, '\'' | '’');
        }
    }
    out
}

pub fn to_sentence_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cap_next = true;
    for ch in input.chars() {
        if ch.is_alphabetic() {
            if cap_next {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
                cap_next = false;
            } else {
                for low in ch.to_lowercase() {
                    out.push(low);
                }
            }
        } else {
            out.push(ch);
            if matches!(ch, '.' | '!' | '?') {
                cap_next = true;
            }
        }
    }
    out
}

pub fn trim_spaces(input: &str, collapse_inner: bool) -> String {
    let trimmed = input.trim();
    if !collapse_inner {
        return trimmed.to_string();
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_space = false;
    for ch in trimmed.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchPreviewChange {
    pub track_id: u64,
    pub file_name: String,
    pub field: FieldKey,
    pub old_value: String,
    pub new_value: String,
}

pub fn preview_batch_action(
    tracks: &[&Track],
    action: &BatchAction,
) -> Result<Vec<BatchPreviewChange>, String> {
    let mut changes = Vec::new();

    match action {
        BatchAction::ChangeCase { target, mode } => {
            for t in tracks {
                for key in target.fields() {
                    let old_val = t.current_tags.get(key);
                    if old_val.is_empty() {
                        continue;
                    }
                    let new_val = match mode {
                        CaseMode::TitleCase => to_title_case(old_val),
                        CaseMode::Upper => old_val.to_uppercase(),
                        CaseMode::Lower => old_val.to_lowercase(),
                        CaseMode::SentenceCase => to_sentence_case(old_val),
                    };
                    if new_val != old_val {
                        changes.push(BatchPreviewChange {
                            track_id: t.id,
                            file_name: t.file_name.clone(),
                            field: key,
                            old_value: old_val.to_string(),
                            new_value: new_val,
                        });
                    }
                }
            }
        }
        BatchAction::TrimWhitespace {
            target,
            collapse_inner,
        } => {
            for t in tracks {
                for key in target.fields() {
                    let old_val = t.current_tags.get(key);
                    if old_val.is_empty() {
                        continue;
                    }
                    let new_val = trim_spaces(old_val, *collapse_inner);
                    if new_val != old_val {
                        changes.push(BatchPreviewChange {
                            track_id: t.id,
                            file_name: t.file_name.clone(),
                            field: key,
                            old_value: old_val.to_string(),
                            new_value: new_val,
                        });
                    }
                }
            }
        }
        BatchAction::RegexReplace {
            target,
            pattern,
            replacement,
            case_insensitive,
        } => {
            if pattern.is_empty() {
                return Err("A regex minta nem lehet üres.".to_string());
            }
            let re = RegexBuilder::new(pattern)
                .case_insensitive(*case_insensitive)
                .build()
                .map_err(|e| format!("Érvénytelen regex: {e}"))?;

            for t in tracks {
                for key in target.fields() {
                    let old_val = t.current_tags.get(key);
                    if old_val.is_empty() {
                        continue;
                    }
                    let new_val = re.replace_all(old_val, replacement.as_str()).into_owned();
                    if new_val != old_val {
                        changes.push(BatchPreviewChange {
                            track_id: t.id,
                            file_name: t.file_name.clone(),
                            field: key,
                            old_value: old_val.to_string(),
                            new_value: new_val,
                        });
                    }
                }
            }
        }
        BatchAction::FormatField {
            target,
            template,
            pad_track,
        } => {
            for t in tracks {
                let old_val = t.current_tags.get(*target);
                let new_val = format_tag_template(&t.current_tags, template, *pad_track);
                if new_val != old_val {
                    changes.push(BatchPreviewChange {
                        track_id: t.id,
                        file_name: t.file_name.clone(),
                        field: *target,
                        old_value: old_val.to_string(),
                        new_value: new_val,
                    });
                }
            }
        }
    }

    Ok(changes)
}

pub fn apply_batch_action(tracks: &mut [Track], selected_ids: &HashSet<u64>, action: &BatchAction) -> Result<usize, String> {
    let refs: Vec<&Track> = tracks.iter().filter(|t| selected_ids.contains(&t.id)).collect();
    let changes = preview_batch_action(&refs, action)?;
    let mut by_id: HashMap<u64, Vec<(FieldKey, String)>> = HashMap::new();
    let count = changes.len();
    for ch in changes {
        by_id
            .entry(ch.track_id)
            .or_default()
            .push((ch.field, ch.new_value));
    }
    for track in tracks.iter_mut() {
        if let Some(updates) = by_id.remove(&track.id) {
            for (field, val) in updates {
                track.current_tags.set(field, val);
            }
        }
    }
    Ok(count)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionGroup {
    pub name: String,
    pub actions: Vec<BatchAction>,
}

impl BatchAction {
    pub fn describe(&self) -> String {
        match self {
            BatchAction::ChangeCase { target, mode } => {
                format!("Kis/nagybetű ({}): {}", target.label(), mode.label())
            }
            BatchAction::TrimWhitespace {
                target,
                collapse_inner,
            } => {
                if *collapse_inner {
                    format!("Szóközök vágása + összevonása ({})", target.label())
                } else {
                    format!("Szélső szóközök vágása ({})", target.label())
                }
            }
            BatchAction::RegexReplace {
                target,
                pattern,
                replacement,
                ..
            } => format!("Regex ({}): /{pattern}/ → \"{replacement}\"", target.label()),
            BatchAction::FormatField {
                target, template, ..
            } => format!("Formázás ({}): {template}", target.label()),
        }
    }
}

pub fn default_action_groups() -> Vec<ActionGroup> {
    vec![
        ActionGroup {
            name: "Alap nagytakarítás (Szóközök + Title Case + Album előadó)".to_string(),
            actions: vec![
                BatchAction::TrimWhitespace {
                    target: FieldTarget::AllTextFields,
                    collapse_inner: true,
                },
                BatchAction::ChangeCase {
                    target: FieldTarget::Single(FieldKey::Title),
                    mode: CaseMode::TitleCase,
                },
                BatchAction::FormatField {
                    target: FieldKey::AlbumArtist,
                    template: "%artist%".to_string(),
                    pad_track: true,
                },
            ],
        },
        ActionGroup {
            name: "Featuring eltávolítása a címből".to_string(),
            actions: vec![
                BatchAction::RegexReplace {
                    target: FieldTarget::Single(FieldKey::Title),
                    pattern: r"\s*[\(\[]?(feat\.|ft\.)[^\)\]]*[\)\]]?".to_string(),
                    replacement: String::new(),
                    case_insensitive: true,
                },
                BatchAction::TrimWhitespace {
                    target: FieldTarget::Single(FieldKey::Title),
                    collapse_inner: true,
                },
            ],
        },
    ]
}

pub fn apply_action_group(
    tracks: &mut [Track],
    selected_ids: &HashSet<u64>,
    group: &ActionGroup,
) -> Result<usize, String> {
    let mut total_changes = 0usize;
    for action in &group.actions {
        total_changes += apply_batch_action(tracks, selected_ids, action)?;
    }
    Ok(total_changes)
}

