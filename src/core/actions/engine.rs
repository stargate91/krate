use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use regex::RegexBuilder;

use crate::core::export::{
    PlaylistOptions, export_metadata_with_options, generate_playlists_with_options,
};
use crate::core::model::{CoverEdit, Track};
use crate::core::pattern::{GenericPatternParser, decode_text_bytes_lossy, format_track_template};

use super::text::{
    convert_codepage_str, resolve_codepage_encoding, to_sentence_case_with_options,
    to_title_case_with_options, trim_spaces,
};
use super::types::{ActionGroup, BatchAction, BatchPreviewChange, CaseMode, FieldTarget};

fn push_change(
    out: &mut Vec<BatchPreviewChange>,
    track: &Track,
    field_name: String,
    old_val: String,
    new_val: String,
) {
    if old_val != new_val {
        out.push(BatchPreviewChange {
            track_id: track.id,
            file_name: track.file_name.clone(),
            field_name,
            old_value: old_val,
            new_value: new_val,
        });
    }
}

fn track_file_stem(track: &Track) -> String {
    track
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&track.file_name)
        .to_string()
}

fn new_filename_from_stem(track: &Track, new_stem: &str) -> String {
    let cleaned = new_stem.trim();
    match track.path.extension().and_then(|e| e.to_str()) {
        Some(ext) if !ext.is_empty() => format!("{cleaned}.{ext}"),
        _ => cleaned.to_string(),
    }
}

fn preview_target_transform(
    tracks: &[&Track],
    target: &FieldTarget,
    changes: &mut Vec<BatchPreviewChange>,
    allow_empty_filename: bool,
    transform: impl Fn(&str) -> String,
) {
    for t in tracks {
        for name in target.field_names_for_track(t) {
            let old_val = t.current_tags.get_any(&name);
            if old_val.is_empty() {
                continue;
            }
            let new_val = transform(&old_val);
            push_change(changes, t, name, old_val, new_val);
        }
        if target.includes_filename() {
            let stem = track_file_stem(t);
            let new_stem = transform(&stem);
            if new_stem != stem && (allow_empty_filename || !new_stem.trim().is_empty()) {
                push_change(
                    changes,
                    t,
                    "_FILENAME".to_string(),
                    t.file_name.clone(),
                    new_filename_from_stem(t, &new_stem),
                );
            }
        }
    }
}

pub fn preview_batch_action(
    tracks: &[&Track],
    action: &BatchAction,
) -> Result<Vec<BatchPreviewChange>, String> {
    let mut changes = Vec::new();

    match action {
        BatchAction::ChangeCase { target, mode } => {
            return preview_batch_action(
                tracks,
                &BatchAction::ChangeCaseCustom {
                    target: target.clone(),
                    mode: *mode,
                    word_delimiters: String::new(),
                    preserve_uppercase: false,
                    sentence_first_only: false,
                },
            );
        }
        BatchAction::ChangeCaseCustom {
            target,
            mode,
            word_delimiters,
            preserve_uppercase,
            sentence_first_only,
        } => {
            preview_target_transform(tracks, target, &mut changes, true, |old_val| match mode {
                CaseMode::TitleCase => {
                    to_title_case_with_options(old_val, word_delimiters, *preserve_uppercase)
                }
                CaseMode::Upper => old_val.to_uppercase(),
                CaseMode::Lower => old_val.to_lowercase(),
                CaseMode::SentenceCase => {
                    to_sentence_case_with_options(old_val, *sentence_first_only)
                }
            });
        }
        BatchAction::TrimWhitespace {
            target,
            collapse_inner,
        } => {
            preview_target_transform(tracks, target, &mut changes, true, |old_val| {
                trim_spaces(old_val, *collapse_inner)
            });
        }
        BatchAction::RegexReplace {
            target,
            pattern,
            replacement,
            case_insensitive,
            whole_words,
        } => {
            if pattern.is_empty() {
                return Err("Regex pattern cannot be empty.".to_string());
            }
            let effective_pattern = if *whole_words {
                format!(r"\b(?:{pattern})\b")
            } else {
                pattern.clone()
            };
            let re = RegexBuilder::new(&effective_pattern)
                .case_insensitive(*case_insensitive)
                .build()
                .map_err(|e| format!("Invalid regex: {e}"))?;

            preview_target_transform(tracks, target, &mut changes, false, |old_val| {
                re.replace_all(old_val, replacement.as_str()).into_owned()
            });
        }
        BatchAction::SimpleReplace {
            target,
            find,
            replace,
            case_sensitive,
            whole_words,
        } => {
            if find.is_empty() {
                return Err("Search text cannot be empty.".to_string());
            }
            let escaped = regex::escape(find);
            let pat = if *whole_words {
                format!(r"\b{escaped}\b")
            } else {
                escaped
            };
            let re = RegexBuilder::new(&pat)
                .case_insensitive(!*case_sensitive)
                .build()
                .map_err(|e| format!("Replace compile error: {e}"))?;

            preview_target_transform(tracks, target, &mut changes, false, |old_val| {
                re.replace_all(old_val, regex::NoExpand(replace.as_str()))
                    .into_owned()
            });
        }
        BatchAction::FormatField {
            target,
            template,
            pad_track,
        } => {
            return preview_batch_action(
                tracks,
                &BatchAction::FormatAnyField {
                    field_name: target.canonical_name().to_string(),
                    template: template.clone(),
                    pad_track: *pad_track,
                },
            );
        }
        BatchAction::FormatAnyField {
            field_name,
            template,
            pad_track,
        } => {
            let canon = field_name.trim().to_ascii_uppercase();
            if canon.is_empty() {
                return Err("Target field cannot be empty.".to_string());
            }
            let total = tracks.len().max(1);
            for (idx, t) in tracks.iter().enumerate() {
                let new_val = format_track_template(t, idx + 1, total, template, *pad_track);
                if canon == "_FILENAME" {
                    let new_file = if !new_val.trim().is_empty() {
                        new_filename_from_stem(t, &new_val)
                    } else {
                        t.file_name.clone()
                    };
                    push_change(
                        &mut changes,
                        t,
                        "_FILENAME".to_string(),
                        t.file_name.clone(),
                        new_file,
                    );
                } else if canon == "_DIRECTORY" {
                    if let Some(old_dir) = t.path.parent()
                        && let Some(new_dir) = resolve_directory_target(old_dir, &new_val)
                    {
                        push_change(
                            &mut changes,
                            t,
                            "_DIRECTORY".to_string(),
                            old_dir.display().to_string(),
                            new_dir.display().to_string(),
                        );
                    }
                } else {
                    let old_val = t.current_tags.get_any(&canon);
                    push_change(&mut changes, t, canon.clone(), old_val, new_val);
                }
            }
        }
        BatchAction::GuessValues {
            source_template,
            target_pattern,
        } => {
            let parser = GenericPatternParser::compile(target_pattern)?;
            let total = tracks.len().max(1);
            for (idx, t) in tracks.iter().enumerate() {
                let src = format_track_template(t, idx + 1, total, source_template, false);
                if let Some((_, pairs)) = parser.parse_line(&src) {
                    for (field_name, new_val) in pairs {
                        let old_val = t.current_tags.get_any(&field_name);
                        push_change(&mut changes, t, field_name, old_val, new_val);
                    }
                }
            }
        }
        BatchAction::ConvertCodepage { target, codepage } => {
            let _ = resolve_codepage_encoding(codepage)?;
            for t in tracks {
                for name in target.field_names_for_track(t) {
                    let old_val = t.current_tags.get_any(&name);
                    if old_val.is_empty() {
                        continue;
                    }
                    let new_val = convert_codepage_str(&old_val, codepage)?;
                    push_change(&mut changes, t, name, old_val, new_val);
                }
            }
        }
        BatchAction::ImportTextFile {
            target_field,
            file_pattern,
        } => {
            let canon = target_field.trim().to_ascii_uppercase();
            if canon.is_empty() {
                return Err("Target field cannot be empty.".to_string());
            }
            if file_pattern.trim().is_empty() {
                return Err("File pattern cannot be empty.".to_string());
            }
            let total = tracks.len().max(1);
            for (idx, t) in tracks.iter().enumerate() {
                let evaluated = format_track_template(t, idx + 1, total, file_pattern, true);
                let p = if std::path::Path::new(&evaluated).is_absolute() {
                    PathBuf::from(&evaluated)
                } else if let Some(dir) = t.path.parent() {
                    dir.join(&evaluated)
                } else {
                    continue;
                };
                if let Ok(bytes) = std::fs::read(&p) {
                    let content = decode_text_bytes_lossy(&bytes);
                    let trimmed = content.trim_end_matches(&['\r', '\n'][..]).to_string();
                    let old_val = t.current_tags.get_any(&canon);
                    push_change(&mut changes, t, canon.clone(), old_val, trimmed);
                }
            }
        }
        BatchAction::GeneratePlaylistStep { .. }
        | BatchAction::ExportStep { .. }
        | BatchAction::Cover(_) => {}
        BatchAction::SplitFieldBySeparator {
            field_name,
            separator,
        } => {
            if separator.is_empty() {
                return Err("Separator cannot be empty.".to_string());
            }
            let canon = field_name.trim().to_ascii_uppercase();
            for t in tracks {
                let old_val = t.current_tags.get_any(&canon);
                if old_val.is_empty() {
                    continue;
                }
                let parts: Vec<String> = old_val
                    .split(separator.as_str())
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty())
                    .collect();
                let new_val = parts.join(r"\\");
                push_change(&mut changes, t, canon.clone(), old_val, new_val);
            }
        }
        BatchAction::MergeDuplicateFields {
            field_name,
            separator,
            remove_duplicates,
        } => {
            let canon = field_name.trim().to_ascii_uppercase();
            for t in tracks {
                let old_val = t.current_tags.get_any(&canon);
                if !old_val.contains(r"\\") {
                    continue;
                }
                let mut seen = HashSet::new();
                let parts: Vec<&str> = old_val
                    .split(r"\\")
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .filter(|p| !*remove_duplicates || seen.insert(p.to_lowercase()))
                    .collect();
                let new_val = parts.join(separator);
                push_change(&mut changes, t, canon.clone(), old_val, new_val);
            }
        }
        BatchAction::RemoveDuplicateFields { field_name } => {
            for t in tracks {
                let targets: Vec<String> = match field_name {
                    Some(name) if !name.trim().is_empty() => {
                        vec![name.trim().to_ascii_uppercase()]
                    }
                    _ => t
                        .current_tags
                        .all_entries()
                        .into_iter()
                        .map(|(k, _)| k)
                        .collect(),
                };
                for canon in targets {
                    let old_val = t.current_tags.get_any(&canon);
                    if !old_val.contains(r"\\") {
                        continue;
                    }
                    let mut seen = HashSet::new();
                    let mut deduped = Vec::new();
                    for part in old_val.split(r"\\").map(str::trim).filter(|p| !p.is_empty()) {
                        if seen.insert(part.to_lowercase()) {
                            deduped.push(part);
                        }
                    }
                    let new_val = deduped.join(r"\\");
                    push_change(&mut changes, t, canon, old_val, new_val);
                }
            }
        }
        BatchAction::RemoveFields { fields } => {
            let targets: Vec<String> = fields
                .iter()
                .map(|f| f.trim().to_ascii_uppercase())
                .filter(|f| !f.is_empty())
                .collect();
            for t in tracks {
                for canon in &targets {
                    if canon == "PICTURE" {
                        let cov_cnt = match &t.cover_edit {
                            CoverEdit::Unchanged { cover_count } => *cover_count,
                            CoverEdit::Modified(v) => v.len(),
                        };
                        if cov_cnt > 0 {
                            push_change(
                                &mut changes,
                                t,
                                "PICTURE".to_string(),
                                format!("<{cov_cnt} cover(s)>"),
                                String::new(),
                            );
                        }
                        continue;
                    }
                    let old_val = t.current_tags.get_any(canon);
                    if !old_val.is_empty() {
                        push_change(&mut changes, t, canon.clone(), old_val, String::new());
                    }
                }
            }
        }
        BatchAction::RemoveFieldsExcept { keep_fields } => {
            let keep: HashSet<String> = keep_fields
                .iter()
                .map(|f| f.trim().to_ascii_uppercase())
                .filter(|f| !f.is_empty())
                .collect();
            for t in tracks {
                for (canon, old_val) in t.current_tags.all_entries() {
                    if !keep.contains(&canon) && !old_val.is_empty() {
                        push_change(&mut changes, t, canon, old_val, String::new());
                    }
                }
                if !keep.contains("PICTURE") {
                    let cov_cnt = match &t.cover_edit {
                        CoverEdit::Unchanged { cover_count } => *cover_count,
                        CoverEdit::Modified(v) => v.len(),
                    };
                    if cov_cnt > 0 {
                        push_change(
                            &mut changes,
                            t,
                            "PICTURE".to_string(),
                            format!("<{cov_cnt} cover(s)>"),
                            String::new(),
                        );
                    }
                }
            }
        }
    }

    Ok(changes)
}

pub fn apply_batch_action(
    tracks: &mut [Track],
    selected_ids: &HashSet<u64>,
    action: &BatchAction,
) -> Result<usize, String> {
    let refs: Vec<&Track> = tracks.iter().filter(|t| selected_ids.contains(&t.id)).collect();
    let changes = preview_batch_action(&refs, action)?;
    let mut by_id: HashMap<u64, Vec<(String, String)>> = HashMap::new();
    let mut count = 0usize;
    let mut clear_covers_ids: HashSet<u64> = HashSet::new();
    for ch in changes {
        if ch.field_name == "_FILENAME" || ch.field_name == "_DIRECTORY" {
            continue;
        }
        if ch.field_name == "PICTURE" {
            count += 1;
            clear_covers_ids.insert(ch.track_id);
            continue;
        }
        count += 1;
        by_id
            .entry(ch.track_id)
            .or_default()
            .push((ch.field_name, ch.new_value));
    }
    for track in tracks.iter_mut() {
        if clear_covers_ids.contains(&track.id) {
            track.cover_edit = CoverEdit::Modified(Vec::new());
        }
        if let Some(updates) = by_id.remove(&track.id) {
            for (field_name, val) in updates {
                track.current_tags.set_any(&field_name, val);
            }
        }
    }
    match action {
        BatchAction::GeneratePlaylistStep {
            template_path,
            format,
            relative_paths,
            title_template,
            sort_pattern,
            no_create_dirs,
        } => {
            let refs: Vec<&Track> = tracks.iter().filter(|t| selected_ids.contains(&t.id)).collect();
            let opts = PlaylistOptions {
                format: *format,
                relative_paths: *relative_paths,
                title_template: title_template.clone(),
                ansi_encoding_for_m3u: false,
            };
            let written = generate_playlists_with_options(
                &refs,
                template_path,
                &opts,
                sort_pattern,
                *no_create_dirs,
            )?;
            count += written.len();
        }
        BatchAction::ExportStep {
            script,
            output_path_pattern,
            append,
            one_file_per_dir,
        } => {
            let refs: Vec<&Track> = tracks.iter().filter(|t| selected_ids.contains(&t.id)).collect();
            let written = export_metadata_with_options(
                &refs,
                script,
                output_path_pattern,
                *append,
                *one_file_per_dir,
            )?;
            count += written.len();
        }
        _ => {}
    }
    Ok(count)
}

pub fn resolve_directory_target(old_dir: &Path, evaluated: &str) -> Option<PathBuf> {
    resolve_directory_target_with_rules(old_dir, evaluated, &[])
}

pub fn resolve_directory_target_with_rules(
    old_dir: &Path,
    evaluated: &str,
    char_rules: &[(String, String)],
) -> Option<PathBuf> {
    let trimmed = evaluated.trim();
    if trimmed.is_empty() {
        return None;
    }
    let clean_seg = |s: &str| -> String {
        crate::core::pattern::sanitize_segment_with_rules(s, char_rules)
    };

    let bytes = trimmed.as_bytes();
    if (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/'))
        || trimmed.starts_with('/')
    {
        let (prefix, rest) = if let Some(stripped) = trimmed.strip_prefix('/') {
            (PathBuf::from("/"), stripped)
        } else {
            (
                PathBuf::from(format!("{}:\\", bytes[0] as char)),
                &trimmed[3..],
            )
        };
        let mut p = prefix;
        for seg in rest.split(['/', '\\']).filter(|s| !s.is_empty()) {
            let cleaned = clean_seg(seg);
            if !cleaned.is_empty() {
                p.push(cleaned);
            }
        }
        return Some(p);
    }

    let parent = old_dir.parent()?;
    let mut p = parent.to_path_buf();
    let mut added = false;
    for seg in trimmed.split(['/', '\\']).filter(|s| !s.is_empty()) {
        if seg == ".." {
            p.pop();
        } else {
            let cleaned = clean_seg(seg);
            if !cleaned.is_empty() {
                p.push(cleaned);
                added = true;
            }
        }
    }
    added.then_some(p)
}

pub fn collect_directory_renames(
    tracks: &[&Track],
    action: &BatchAction,
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let changes = preview_batch_action(tracks, action)?;
    let track_map: HashMap<u64, &Track> = tracks.iter().map(|&t| (t.id, t)).collect();
    let mut seen = HashSet::new();
    let mut jobs = Vec::new();
    for ch in changes {
        if ch.field_name == "_DIRECTORY"
            && let Some(tr) = track_map.get(&ch.track_id)
            && let Some(old_dir) = tr.path.parent()
        {
            let old_pb = old_dir.to_path_buf();
            let new_pb = PathBuf::from(&ch.new_value);
            if old_pb != new_pb && seen.insert(old_pb.clone()) {
                jobs.push((old_pb, new_pb));
            }
        }
    }
    Ok(jobs)
}

pub fn collect_filename_renames(
    tracks: &[&Track],
    action: &BatchAction,
) -> Result<Vec<(u64, PathBuf, String)>, String> {
    let changes = preview_batch_action(tracks, action)?;
    let track_map: HashMap<u64, &Track> = tracks.iter().map(|&t| (t.id, t)).collect();
    let mut jobs = Vec::new();
    for ch in changes {
        if ch.field_name == "_FILENAME"
            && let Some(tr) = track_map.get(&ch.track_id)
        {
            jobs.push((tr.id, tr.path.clone(), ch.new_value));
        }
    }
    Ok(jobs)
}

pub fn apply_action_group(
    tracks: &mut [Track],
    selected_ids: &HashSet<u64>,
    group: &ActionGroup,
) -> Result<usize, String> {
    let mut total_changes = 0usize;
    for (idx, action) in group.actions.iter().enumerate() {
        if group.disabled_steps.contains(&idx) {
            continue;
        }
        total_changes += apply_batch_action(tracks, selected_ids, action)?;
    }
    Ok(total_changes)
}

pub fn preview_action_group(
    tracks: &[&Track],
    group: &ActionGroup,
) -> Result<Vec<BatchPreviewChange>, String> {
    let mut sim: Vec<Track> = tracks.iter().map(|&t| t.clone()).collect();
    let ids: HashSet<u64> = sim.iter().map(|t| t.id).collect();
    for (idx, action) in group.actions.iter().enumerate() {
        if group.disabled_steps.contains(&idx) {
            continue;
        }
        match action {
            BatchAction::GeneratePlaylistStep { .. }
            | BatchAction::ExportStep { .. }
            | BatchAction::Cover(_) => {}
            _ => {
                let _ = apply_batch_action(&mut sim, &ids, action)?;
            }
        }
    }
    let mut changes = Vec::new();
    for (orig, after) in tracks.iter().zip(sim.iter()) {
        let mut keys: Vec<String> = orig
            .current_tags
            .all_entries()
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        for (k, _) in after.current_tags.all_entries() {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        for k in keys {
            let old_v = orig.current_tags.get_any(&k);
            let new_v = after.current_tags.get_any(&k);
            if old_v != new_v {
                changes.push(BatchPreviewChange {
                    track_id: orig.id,
                    file_name: orig.file_name.clone(),
                    field_name: k,
                    old_value: old_v,
                    new_value: new_v,
                });
            }
        }
    }
    Ok(changes)
}

