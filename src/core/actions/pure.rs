use std::collections::HashSet;

use regex::RegexBuilder;

use crate::core::model::Track;
use crate::core::pattern::{GenericPatternParser, format_track_template};

use super::text::{
    convert_codepage_str, resolve_codepage_encoding, to_sentence_case_with_options,
    to_title_case_with_options,
};
use super::types::{BatchAction, BatchPreviewChange, CaseMode, FieldTarget};

pub(super) fn push_change(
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

pub(super) fn new_filename_from_stem(track: &Track, new_stem: &str) -> String {
    let cleaned = new_stem.trim();
    match track.path.extension().and_then(|e| e.to_str()) {
        Some(ext) if !ext.is_empty() => format!("{cleaned}.{ext}"),
        _ => cleaned.to_string(),
    }
}

fn replace_ascii_ignore_case(haystack: &str, needle: &str, replacement: &str) -> String {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return haystack.to_string();
    }
    let mut out: Option<String> = None;
    let mut last = 0usize;
    let mut i = 0usize;
    while i + n.len() <= h.len() {
        if h[i..i + n.len()].eq_ignore_ascii_case(n) {
            let buf = out.get_or_insert_with(|| String::with_capacity(haystack.len()));
            buf.push_str(&haystack[last..i]);
            buf.push_str(replacement);
            i += n.len();
            last = i;
        } else {
            i += 1;
        }
    }
    match out {
        Some(mut buf) => {
            buf.push_str(&haystack[last..]);
            buf
        }
        None => haystack.to_string(),
    }
}

fn emit_target_transform(
    tracks: &[&Track],
    target: &FieldTarget,
    allow_empty_filename: bool,
    mut transform: impl FnMut(&str) -> String,
    on_change: &mut dyn FnMut(usize, &Track, String, String, String),
) {
    for (idx, t) in tracks.iter().enumerate() {
        for name in target.field_names_for_track(t) {
            let old_val = t.current_tags.get_any(&name);
            if old_val.is_empty() {
                continue;
            }
            let new_val = transform(&old_val);
            if old_val != new_val {
                on_change(idx, t, name, old_val, new_val);
            }
        }
        if target.includes_filename() {
            let stem = track_file_stem(t);
            let new_stem = transform(&stem);
            if new_stem != stem && (allow_empty_filename || !new_stem.trim().is_empty()) {
                let new_file = new_filename_from_stem(t, &new_stem);
                if t.file_name != new_file {
                    on_change(
                        idx,
                        t,
                        "_FILENAME".to_string(),
                        t.file_name.clone(),
                        new_file,
                    );
                }
            }
        }
        if target.includes_directory()
            && let Some(old_dir) = t.path.parent()
            && let Some(old_name) = old_dir.file_name().and_then(|n| n.to_str())
        {
            let new_raw = transform(old_name);
            let new_seg = crate::core::pattern::sanitize_segment_with_rules(&new_raw, &[]);
            if !new_seg.trim().is_empty()
                && new_seg != old_name
                && let Some(parent) = old_dir.parent()
            {
                let new_dir = parent.join(&new_seg);
                on_change(
                    idx,
                    t,
                    "_DIRECTORY".to_string(),
                    old_dir.display().to_string(),
                    new_dir.display().to_string(),
                );
            }
        }
    }
}

/// Computes preview changes for pure in-memory batch actions (no disk/file reads).
/// Returns `Ok(None)` when `action` requires path resolution or filesystem I/O.
pub(super) fn preview_pure_batch_action(
    tracks: &[&Track],
    action: &BatchAction,
) -> Result<Option<Vec<BatchPreviewChange>>, String> {
    let mut changes = Vec::new();
    let handled = run_pure_batch_action(tracks, action, &mut |_, t, field_name, old_val, new_val| {
        push_change(&mut changes, t, field_name, old_val, new_val);
    })?;
    if handled {
        Ok(Some(changes))
    } else {
        Ok(None)
    }
}

/// Executes a pure in-memory batch action, invoking `on_change` for every field diff.
/// Returns `Ok(false)` when `action` requires path resolution or filesystem I/O.
pub(super) fn run_pure_batch_action(
    tracks: &[&Track],
    action: &BatchAction,
    on_change: &mut dyn FnMut(usize, &Track, String, String, String),
) -> Result<bool, String> {
    match action {
        BatchAction::ChangeCaseCustom {
            target,
            mode,
            word_delimiters,
            preserve_uppercase,
            sentence_first_only,
        } => {
            emit_target_transform(
                tracks,
                target,
                true,
                |old_val| match mode {
                    CaseMode::TitleCase => {
                        to_title_case_with_options(old_val, word_delimiters, *preserve_uppercase)
                    }
                    CaseMode::Upper => old_val.to_uppercase(),
                    CaseMode::Lower => old_val.to_lowercase(),
                    CaseMode::SentenceCase => {
                        to_sentence_case_with_options(old_val, *sentence_first_only)
                    }
                },
                on_change,
            );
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

            emit_target_transform(
                tracks,
                target,
                false,
                |old_val| re.replace_all(old_val, replacement.as_str()).into_owned(),
                on_change,
            );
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
            if !*whole_words && *case_sensitive {
                emit_target_transform(
                    tracks,
                    target,
                    false,
                    |old_val| {
                        if old_val.contains(find.as_str()) {
                            old_val.replace(find.as_str(), replace.as_str())
                        } else {
                            old_val.to_string()
                        }
                    },
                    on_change,
                );
            } else if !*whole_words && !*case_sensitive && find.is_ascii() {
                let mut fallback_re: Option<regex::Regex> = None;
                let mut compile_err: Option<String> = None;
                emit_target_transform(
                    tracks,
                    target,
                    false,
                    |old_val| {
                        if old_val.is_ascii() {
                            return replace_ascii_ignore_case(old_val, find, replace);
                        }
                        if compile_err.is_some() {
                            return old_val.to_string();
                        }
                        if fallback_re.is_none() {
                            match RegexBuilder::new(&regex::escape(find))
                                .case_insensitive(true)
                                .build()
                            {
                                Ok(re) => fallback_re = Some(re),
                                Err(e) => {
                                    compile_err = Some(format!("Replace compile error: {e}"));
                                    return old_val.to_string();
                                }
                            }
                        }
                        fallback_re
                            .as_ref()
                            .unwrap()
                            .replace_all(old_val, regex::NoExpand(replace.as_str()))
                            .into_owned()
                    },
                    on_change,
                );
                if let Some(err) = compile_err {
                    return Err(err);
                }
            } else {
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

                emit_target_transform(
                    tracks,
                    target,
                    false,
                    |old_val| {
                        re.replace_all(old_val, regex::NoExpand(replace.as_str()))
                            .into_owned()
                    },
                    on_change,
                );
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
                        if old_val != new_val {
                            on_change(idx, t, field_name, old_val, new_val);
                        }
                    }
                } else {
                    tracing::debug!(track = %t.file_name, src = %src, "GuessValues pattern did not match track");
                }
            }
        }
        BatchAction::ConvertCodepage { target, codepage } => {
            let _ = resolve_codepage_encoding(codepage)?;
            let mut conv_err: Option<String> = None;
            emit_target_transform(
                tracks,
                target,
                false,
                |old_val| match convert_codepage_str(old_val, codepage) {
                    Ok(s) => s,
                    Err(e) => {
                        if conv_err.is_none() {
                            conv_err = Some(e);
                        }
                        old_val.to_string()
                    }
                },
                on_change,
            );
            if let Some(e) = conv_err {
                return Err(e);
            }
        }
        BatchAction::SplitFieldBySeparator {
            field_name,
            separator,
        } => {
            if separator.is_empty() {
                return Err("Separator cannot be empty.".to_string());
            }
            let canon = field_name.trim().to_ascii_uppercase();
            for (idx, t) in tracks.iter().enumerate() {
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
                if old_val != new_val {
                    on_change(idx, t, canon.clone(), old_val, new_val);
                }
            }
        }
        BatchAction::MergeDuplicateFields {
            field_name,
            separator,
            remove_duplicates,
        } => {
            let canon = field_name.trim().to_ascii_uppercase();
            for (idx, t) in tracks.iter().enumerate() {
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
                if old_val != new_val {
                    on_change(idx, t, canon.clone(), old_val, new_val);
                }
            }
        }
        BatchAction::RemoveDuplicateFields { field_name } => {
            for (idx, t) in tracks.iter().enumerate() {
                let targets: Vec<String> = match field_name {
                    Some(name) if !name.trim().is_empty() => {
                        vec![name.trim().to_ascii_uppercase()]
                    }
                    _ => {
                        let mut ks: Vec<String> = crate::core::model::FieldKey::ALL
                            .iter()
                            .filter(|&&fk| !t.current_tags.get(fk).is_empty())
                            .map(|fk| fk.canonical_name().to_string())
                            .collect();
                        ks.extend(t.current_tags.extra.keys().cloned());
                        ks
                    }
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
                    if old_val != new_val {
                        on_change(idx, t, canon, old_val, new_val);
                    }
                }
            }
        }
        BatchAction::RemoveFields { fields } => {
            let targets: Vec<String> = fields
                .iter()
                .map(|f| f.trim().to_ascii_uppercase())
                .filter(|f| !f.is_empty())
                .collect();
            for (idx, t) in tracks.iter().enumerate() {
                for canon in &targets {
                    if canon == "PICTURE" {
                        let cov_cnt = t.cover_edit.cover_count();
                        if cov_cnt > 0 {
                            on_change(
                                idx,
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
                        on_change(idx, t, canon.clone(), old_val, String::new());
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
            for (idx, t) in tracks.iter().enumerate() {
                for (canon, old_val) in t.current_tags.all_entries() {
                    if !keep.contains(&canon) && !old_val.is_empty() {
                        on_change(idx, t, canon, old_val, String::new());
                    }
                }
                if !keep.contains("PICTURE") {
                    let cov_cnt = t.cover_edit.cover_count();
                    if cov_cnt > 0 {
                        on_change(
                            idx,
                            t,
                            "PICTURE".to_string(),
                            format!("<{cov_cnt} cover(s)>"),
                            String::new(),
                        );
                    }
                }
            }
        }
        BatchAction::FormatAnyField { .. }
        | BatchAction::ImportTextFile { .. }
        | BatchAction::GeneratePlaylistStep { .. }
        | BatchAction::ExportStep { .. }
        | BatchAction::Cover(_) => return Ok(false),
    }

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::{AudioProperties, CoverEdit, SharedTagData};
    use std::path::PathBuf;

    #[test]
    fn directory_target_transforms_parent_folder_name() {
        let tr = Track {
            id: 1,
            path: PathBuf::from("C:/Music/my album/01.flac"),
            file_name: "01.flac".to_string(),
            original_tags: SharedTagData::default(),
            current_tags: SharedTagData::default(),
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
        };
        let act = BatchAction::ChangeCaseCustom {
            target: FieldTarget::Directory,
            mode: CaseMode::TitleCase,
            word_delimiters: String::new(),
            preserve_uppercase: false,
            sentence_first_only: true,
        };
        let changes = preview_pure_batch_action(&[&tr], &act).unwrap().unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].field_name, "_DIRECTORY");
        assert_eq!(
            changes[0].new_value,
            PathBuf::from("C:/Music").join("My Album").display().to_string()
        );
    }
}

