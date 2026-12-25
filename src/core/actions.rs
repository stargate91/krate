use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use encoding_rs::Encoding;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};

use crate::core::export::{
    PlaylistFormat, PlaylistOptions, export_metadata_with_options,
    generate_playlists_with_options,
};
use crate::core::io::CoverTargetFormat;
use crate::core::model::{CoverEdit, CoverKind, FieldKey, Track};
use crate::core::pattern::{GenericPatternParser, decode_text_bytes_lossy, format_track_template};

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
            CaseMode::TitleCase => "Title Case (Every Word Capitalized)",
            CaseMode::Upper => "UPPERCASE",
            CaseMode::Lower => "lowercase",
            CaseMode::SentenceCase => "Sentence case",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldTarget {
    AllTextFields,
    AllWithFilename,
    Filename,
    Single(FieldKey),
    Custom(String),
}

impl FieldTarget {
    pub fn fields(&self) -> Vec<FieldKey> {
        match self {
            FieldTarget::AllTextFields | FieldTarget::AllWithFilename => vec![
                FieldKey::Title,
                FieldKey::Artist,
                FieldKey::Album,
                FieldKey::AlbumArtist,
                FieldKey::Composer,
                FieldKey::Genre,
                FieldKey::Comment,
            ],
            FieldTarget::Single(k) => vec![*k],
            FieldTarget::Filename | FieldTarget::Custom(_) => Vec::new(),
        }
    }

    pub fn field_names_for_track(&self, track: &Track) -> Vec<String> {
        match self {
            FieldTarget::AllTextFields | FieldTarget::AllWithFilename => {
                let mut names: Vec<String> = self
                    .fields()
                    .into_iter()
                    .map(|k| k.canonical_name().to_string())
                    .collect();
                for k in track.current_tags.extra.keys() {
                    if !names.iter().any(|existing| existing == k) {
                        names.push(k.clone());
                    }
                }
                names
            }
            FieldTarget::Single(k) => vec![k.canonical_name().to_string()],
            FieldTarget::Custom(name) => vec![name.trim().to_ascii_uppercase()],
            FieldTarget::Filename => Vec::new(),
        }
    }

    pub fn includes_filename(&self) -> bool {
        matches!(
            self,
            FieldTarget::Filename | FieldTarget::AllWithFilename
        )
    }

    pub fn label(&self) -> &str {
        match self {
            FieldTarget::AllTextFields => "_TAG (All Tag Fields)",
            FieldTarget::AllWithFilename => "_ALL (Tags + Filename)",
            FieldTarget::Filename => "_FILENAME",
            FieldTarget::Single(k) => k.label(),
            FieldTarget::Custom(name) => name.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchAction {
    ChangeCase {
        target: FieldTarget,
        mode: CaseMode,
    },
    ChangeCaseCustom {
        target: FieldTarget,
        mode: CaseMode,
        word_delimiters: String,
        #[serde(default)]
        preserve_uppercase: bool,
        #[serde(default)]
        sentence_first_only: bool,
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
        #[serde(default)]
        whole_words: bool,
    },
    SimpleReplace {
        target: FieldTarget,
        find: String,
        replace: String,
        case_sensitive: bool,
        whole_words: bool,
    },
    FormatField {
        target: FieldKey,
        template: String,
        pad_track: bool,
    },
    FormatAnyField {
        field_name: String,
        template: String,
        pad_track: bool,
    },
    GuessValues {
        source_template: String,
        target_pattern: String,
    },
    ConvertCodepage {
        target: FieldTarget,
        codepage: String,
    },
    ImportTextFile {
        target_field: String,
        file_pattern: String,
    },
    SplitFieldBySeparator {
        field_name: String,
        separator: String,
    },
    MergeDuplicateFields {
        field_name: String,
        separator: String,
        #[serde(default)]
        remove_duplicates: bool,
    },
    RemoveDuplicateFields {
        field_name: Option<String>,
    },
    RemoveFields {
        fields: Vec<String>,
    },
    RemoveFieldsExcept {
        keep_fields: Vec<String>,
    },
    GeneratePlaylistStep {
        template_path: String,
        #[serde(default)]
        format: PlaylistFormat,
        #[serde(default = "default_true")]
        relative_paths: bool,
        #[serde(default = "default_playlist_title_tpl")]
        title_template: String,
        #[serde(default)]
        sort_pattern: String,
        #[serde(default)]
        no_create_dirs: bool,
    },
    ExportStep {
        script: String,
        output_path_pattern: String,
        #[serde(default)]
        append: bool,
        #[serde(default)]
        one_file_per_dir: bool,
    },
    Cover(CoverBatchAction),
}

fn default_playlist_title_tpl() -> String {
    "%artist% - %title%".to_string()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoverExportOverwrite {
    #[default]
    Rename,
    Overwrite,
    Skip,
}

impl CoverExportOverwrite {
    pub fn label(self) -> &'static str {
        match self {
            CoverExportOverwrite::Rename => "Rename numbered (_2, _3)",
            CoverExportOverwrite::Overwrite => "Overwrite existing",
            CoverExportOverwrite::Skip => "Skip existing",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoverBatchAction {
    ImportFromFile {
        pattern: String,
        pic_type: CoverKind,
        #[serde(default)]
        delete_existing: bool,
    },
    ExportToFile {
        pattern: String,
        filter_kind: Option<CoverKind>,
        export_all: bool,
        #[serde(default)]
        overwrite_mode: CoverExportOverwrite,
        #[serde(default)]
        skip_duplicates: bool,
    },
    AdjustCover {
        max_dim: Option<u32>,
        target_format: CoverTargetFormat,
        quality: u8,
        #[serde(default)]
        max_size_kb: Option<u32>,
        #[serde(default)]
        filter_kind: Option<CoverKind>,
    },
    SetCoverProperties {
        pic_type: CoverKind,
        #[serde(default)]
        description: Option<String>,
        #[serde(default = "default_true")]
        update_type: bool,
        #[serde(default)]
        filter_kind: Option<CoverKind>,
    },
}

pub const SUPPORTED_CODEPAGES: &[&str] = &[
    "system-ansi",
    "windows-1250",
    "iso-8859-2",
    "windows-1251",
    "windows-1252",
    "iso-8859-1",
    "windows-1253",
    "windows-1254",
    "windows-1255",
    "windows-1256",
    "windows-1257",
    "windows-1258",
    "iso-8859-3",
    "iso-8859-4",
    "iso-8859-5",
    "iso-8859-6",
    "iso-8859-7",
    "iso-8859-8",
    "iso-8859-13",
    "iso-8859-15",
    "koi8-r",
    "koi8-u",
    "ibm866",
    "macintosh",
    "shift_jis",
    "euc-jp",
    "gbk",
    "big5",
    "euc-kr",
    "windows-874",
    "utf-8-double",
];

pub fn to_title_case_with_options(
    input: &str,
    custom_delims: &str,
    preserve_uppercase: bool,
) -> String {
    let mut out = String::with_capacity(input.len());
    let mut start_of_word = true;
    for ch in input.chars() {
        let is_delim = if custom_delims.is_empty() {
            !ch.is_alphanumeric() && !matches!(ch, '\'' | '’')
        } else {
            custom_delims.contains(ch)
        };
        if is_delim || !ch.is_alphanumeric() {
            out.push(ch);
            if is_delim {
                start_of_word = true;
            }
        } else if start_of_word || (preserve_uppercase && ch.is_uppercase()) {
            for up in ch.to_uppercase() {
                out.push(up);
            }
            start_of_word = false;
        } else {
            for low in ch.to_lowercase() {
                out.push(low);
            }
        }
    }
    out
}

pub fn to_title_case_with_delimiters(input: &str, custom_delims: &str) -> String {
    to_title_case_with_options(input, custom_delims, false)
}

pub fn to_title_case(input: &str) -> String {
    to_title_case_with_delimiters(input, "")
}

fn resolve_codepage_encoding(codepage: &str) -> Result<&'static Encoding, String> {
    let cp_norm = codepage.trim().to_ascii_lowercase();
    if cp_norm == "utf-8-double" {
        return Ok(encoding_rs::UTF_8);
    }
    if cp_norm == "system-ansi" {
        #[cfg(windows)]
        {
            unsafe extern "system" {
                fn GetACP() -> u32;
            }
            let acp = unsafe { GetACP() };
            let enc = match acp {
                874 => encoding_rs::WINDOWS_874,
                932 => encoding_rs::SHIFT_JIS,
                936 => encoding_rs::GBK,
                949 => encoding_rs::EUC_KR,
                950 => encoding_rs::BIG5,
                1250 => encoding_rs::WINDOWS_1250,
                1251 => encoding_rs::WINDOWS_1251,
                1252 => encoding_rs::WINDOWS_1252,
                1253 => encoding_rs::WINDOWS_1253,
                1254 => encoding_rs::WINDOWS_1254,
                1255 => encoding_rs::WINDOWS_1255,
                1256 => encoding_rs::WINDOWS_1256,
                1257 => encoding_rs::WINDOWS_1257,
                1258 => encoding_rs::WINDOWS_1258,
                65001 => encoding_rs::UTF_8,
                _ => encoding_rs::WINDOWS_1252,
            };
            return Ok(enc);
        }
        #[cfg(not(windows))]
        return Ok(encoding_rs::WINDOWS_1252);
    }
    Encoding::for_label(cp_norm.as_bytes())
        .ok_or_else(|| format!("Unsupported codepage: {codepage}"))
}

pub fn convert_codepage_str(input: &str, codepage: &str) -> Result<String, String> {
    let enc = resolve_codepage_encoding(codepage)?;

    let mut raw_bytes = Vec::with_capacity(input.len());
    for ch in input.chars() {
        let code = ch as u32;
        if code <= 0xFF {
            raw_bytes.push(code as u8);
        } else {
            let mut s = [0u8; 4];
            let ch_str = ch.encode_utf8(&mut s);
            let (cp_bytes, _, had_unmapped) = encoding_rs::WINDOWS_1252.encode(ch_str);
            if !had_unmapped {
                raw_bytes.extend_from_slice(&cp_bytes);
            } else {
                raw_bytes.extend_from_slice(ch_str.as_bytes());
            }
        }
    }
    let (decoded, _, _) = enc.decode(&raw_bytes);
    Ok(decoded.into_owned())
}

pub fn to_sentence_case_with_options(input: &str, first_only: bool) -> String {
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
            if !first_only && matches!(ch, '.' | '!' | '?') {
                cap_next = true;
            }
        }
    }
    out
}

pub fn to_sentence_case(input: &str) -> String {
    to_sentence_case_with_options(input, false)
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
    pub field_name: String,
    pub old_value: String,
    pub new_value: String,
}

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
            let apply_case = |old_val: &str| match mode {
                CaseMode::TitleCase => {
                    to_title_case_with_options(old_val, word_delimiters, *preserve_uppercase)
                }
                CaseMode::Upper => old_val.to_uppercase(),
                CaseMode::Lower => old_val.to_lowercase(),
                CaseMode::SentenceCase => {
                    to_sentence_case_with_options(old_val, *sentence_first_only)
                }
            };
            for t in tracks {
                for name in target.field_names_for_track(t) {
                    let old_val = t.current_tags.get_any(&name);
                    if old_val.is_empty() {
                        continue;
                    }
                    let new_val = apply_case(&old_val);
                    push_change(&mut changes, t, name, old_val, new_val);
                }
                if target.includes_filename() {
                    let stem = track_file_stem(t);
                    let new_stem = apply_case(&stem);
                    if new_stem != stem {
                        push_change(
                            &mut changes,
                            t,
                            "_FILENAME".to_string(),
                            t.file_name.clone(),
                            new_filename_from_stem(t, &new_stem),
                        );
                    }
                }
            }
        }
        BatchAction::TrimWhitespace {
            target,
            collapse_inner,
        } => {
            for t in tracks {
                for name in target.field_names_for_track(t) {
                    let old_val = t.current_tags.get_any(&name);
                    if old_val.is_empty() {
                        continue;
                    }
                    let new_val = trim_spaces(&old_val, *collapse_inner);
                    push_change(&mut changes, t, name, old_val, new_val);
                }
                if target.includes_filename() {
                    let stem = track_file_stem(t);
                    let new_stem = trim_spaces(&stem, *collapse_inner);
                    if new_stem != stem {
                        push_change(
                            &mut changes,
                            t,
                            "_FILENAME".to_string(),
                            t.file_name.clone(),
                            new_filename_from_stem(t, &new_stem),
                        );
                    }
                }
            }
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

            for t in tracks {
                for name in target.field_names_for_track(t) {
                    let old_val = t.current_tags.get_any(&name);
                    if old_val.is_empty() {
                        continue;
                    }
                    let new_val = re.replace_all(&old_val, replacement.as_str()).into_owned();
                    push_change(&mut changes, t, name, old_val, new_val);
                }
                if target.includes_filename() {
                    let stem = track_file_stem(t);
                    let new_stem = re.replace_all(&stem, replacement.as_str()).into_owned();
                    if new_stem != stem && !new_stem.trim().is_empty() {
                        push_change(
                            &mut changes,
                            t,
                            "_FILENAME".to_string(),
                            t.file_name.clone(),
                            new_filename_from_stem(t, &new_stem),
                        );
                    }
                }
            }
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

            for t in tracks {
                for name in target.field_names_for_track(t) {
                    let old_val = t.current_tags.get_any(&name);
                    if old_val.is_empty() {
                        continue;
                    }
                    let new_val = re
                        .replace_all(&old_val, regex::NoExpand(replace.as_str()))
                        .into_owned();
                    push_change(&mut changes, t, name, old_val, new_val);
                }
                if target.includes_filename() {
                    let stem = track_file_stem(t);
                    let new_stem = re
                        .replace_all(&stem, regex::NoExpand(replace.as_str()))
                        .into_owned();
                    if new_stem != stem && !new_stem.trim().is_empty() {
                        push_change(
                            &mut changes,
                            t,
                            "_FILENAME".to_string(),
                            t.file_name.clone(),
                            new_filename_from_stem(t, &new_stem),
                        );
                    }
                }
            }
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
    if (bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/'))
        || trimmed.starts_with('/')
    {
        let (prefix, rest) = if trimmed.starts_with('/') {
            (PathBuf::from("/"), &trimmed[1..])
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

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionGroup {
    pub name: String,
    pub actions: Vec<BatchAction>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub disabled_steps: Vec<usize>,
}

impl BatchAction {
    pub fn describe(&self) -> String {
        match self {
            BatchAction::ChangeCase { target, mode } => {
                format!("Case ({}): {}", target.label(), mode.label())
            }
            BatchAction::ChangeCaseCustom {
                target,
                mode,
                word_delimiters,
                preserve_uppercase,
                ..
            } => {
                let suffix = if *preserve_uppercase { " [keep UPPER]" } else { "" };
                if word_delimiters.is_empty() {
                    format!("Case ({}): {}{suffix}", target.label(), mode.label())
                } else {
                    format!(
                        "Case ({}): {} [delims: {word_delimiters}]{suffix}",
                        target.label(),
                        mode.label()
                    )
                }
            }
            BatchAction::TrimWhitespace {
                target,
                collapse_inner,
            } => {
                if *collapse_inner {
                    format!("Trim & collapse spaces ({})", target.label())
                } else {
                    format!("Trim spaces ({})", target.label())
                }
            }
            BatchAction::RegexReplace {
                target,
                pattern,
                replacement,
                ..
            } => format!("Regex ({}): /{pattern}/ -> \"{replacement}\"", target.label()),
            BatchAction::SimpleReplace {
                target,
                find,
                replace,
                ..
            } => format!("Replace ({}): \"{find}\" -> \"{replace}\"", target.label()),
            BatchAction::FormatField {
                target, template, ..
            } => format!("Format ({}): {template}", target.label()),
            BatchAction::FormatAnyField {
                field_name,
                template,
                ..
            } => format!("Format ({field_name}): {template}"),
            BatchAction::GuessValues {
                source_template,
                target_pattern,
            } => format!("Guess: {source_template} -> {target_pattern}"),
            BatchAction::ConvertCodepage { target, codepage } => {
                format!("Convert Codepage ({}): {codepage}", target.label())
            }
            BatchAction::ImportTextFile {
                target_field,
                file_pattern,
            } => format!("Import Text File ({target_field}): {file_pattern}"),
            BatchAction::SplitFieldBySeparator {
                field_name,
                separator,
            } => format!("Split ({field_name}) by \"{separator}\""),
            BatchAction::MergeDuplicateFields {
                field_name,
                separator,
                ..
            } => format!("Merge ({field_name}) with \"{separator}\""),
            BatchAction::RemoveDuplicateFields { field_name } => match field_name {
                Some(f) => format!("Remove duplicates ({f})"),
                None => "Remove duplicates (All fields)".to_string(),
            },
            BatchAction::RemoveFields { fields } => {
                format!("Remove fields: {}", fields.join(", "))
            }
            BatchAction::RemoveFieldsExcept { keep_fields } => {
                format!("Remove all except: {}", keep_fields.join(", "))
            }
            BatchAction::GeneratePlaylistStep { template_path, .. } => {
                format!("Generate Playlist: {template_path}")
            }
            BatchAction::ExportStep { output_path_pattern, .. } => {
                format!("Export: {output_path_pattern}")
            }
            BatchAction::Cover(c) => match c {
                CoverBatchAction::ImportFromFile { pattern, pic_type, .. } => {
                    format!("Import Cover ({}): {pattern}", pic_type.label())
                }
                CoverBatchAction::ExportToFile { pattern, .. } => {
                    format!("Export Cover: {pattern}")
                }
                CoverBatchAction::AdjustCover { max_dim, target_format, max_size_kb, .. } => {
                    format!(
                        "Adjust Cover ({}, max={:?}, kb={:?})",
                        target_format.label(),
                        max_dim,
                        max_size_kb
                    )
                }
                CoverBatchAction::SetCoverProperties { pic_type, description, update_type, .. } => {
                    format!(
                        "Set Cover Props (type={}, desc={:?})",
                        if *update_type { pic_type.label() } else { "keep" },
                        description
                    )
                }
            },
        }
    }
}

pub fn default_action_groups() -> Vec<ActionGroup> {
    vec![
        ActionGroup {
            name: "Standard Cleanup (Trim + Title Case + Album Artist)".to_string(),
            enabled: true,
            disabled_steps: Vec::new(),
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
            name: "Strip Featuring from Title".to_string(),
            enabled: true,
            disabled_steps: Vec::new(),
            actions: vec![
                BatchAction::RegexReplace {
                    target: FieldTarget::Single(FieldKey::Title),
                    pattern: r"\s*[\(\[]?(feat\.|ft\.)[^\)\]]*[\)\]]?".to_string(),
                    replacement: String::new(),
                    case_insensitive: true,
                    whole_words: false,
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

pub fn default_actions_dir() -> PathBuf {
    if let Some(portable) = crate::core::settings::detect_portable_dir() {
        return portable.join("krate_data").join("actions");
    }
    #[cfg(windows)]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("krate").join("actions");
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("krate").join("actions");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config").join("krate").join("actions");
        }
    }
    PathBuf::from("actions")
}

fn sanitize_mta_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "action_group.mta".to_string()
    } else {
        format!("{trimmed}.mta")
    }
}

pub fn load_mta_action_groups_from_dir(dir: &Path) -> Vec<ActionGroup> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("mta"))
            && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
            && let Ok(text) = std::fs::read_to_string(&p)
            && let Ok(grp) = parse_mta_ini(stem, &text)
        {
            out.push(grp);
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

pub fn sync_action_group_mta(dir: &Path, group: &ActionGroup) {
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join(sanitize_mta_filename(&group.name));
    let _ = std::fs::write(path, format_mta_ini(group));
}

pub fn delete_action_group_mta(dir: &Path, name: &str) {
    let path = dir.join(sanitize_mta_filename(name));
    let _ = std::fs::remove_file(path);
}

fn parse_mta_target(raw: &str) -> FieldTarget {
    let t = raw.trim();
    match t.to_ascii_uppercase().as_str() {
        "_TAG" | "" => FieldTarget::AllTextFields,
        "_ALL" => FieldTarget::AllWithFilename,
        "_FILENAME" => FieldTarget::Filename,
        other => match FieldKey::from_name(other) {
            Some(fk) => FieldTarget::Single(fk),
            None => FieldTarget::Custom(other.to_string()),
        },
    }
}

fn format_mta_target(target: &FieldTarget) -> String {
    match target {
        FieldTarget::AllTextFields => "_TAG".to_string(),
        FieldTarget::AllWithFilename => "_ALL".to_string(),
        FieldTarget::Filename => "_FILENAME".to_string(),
        FieldTarget::Single(k) => k.canonical_name().to_string(),
        FieldTarget::Custom(name) => name.to_ascii_uppercase(),
    }
}

/// Parses an Mp3tag `.mta` INI-formatted Action Group file.
pub fn parse_mta_ini(name: &str, content: &str) -> Result<ActionGroup, String> {
    let mut sections: Vec<HashMap<String, String>> = Vec::new();
    let mut current: Option<HashMap<String, String>> = None;

    for raw_line in content.lines() {
        let l = raw_line.trim().trim_start_matches('\u{FEFF}');
        if l.is_empty() || l.starts_with(';') {
            continue;
        }
        if l.starts_with('[') && l.ends_with(']') {
            if let Some(sec) = current.take() {
                sections.push(sec);
            }
            current = Some(HashMap::new());
            continue;
        }
        if let Some((k, v)) = l.split_once('=')
            && let Some(sec) = &mut current
        {
            sec.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    if let Some(sec) = current.take() {
        sections.push(sec);
    }

    let mut actions = Vec::new();
    for sec in sections {
        let t_val = sec.get("T").map(|s| s.trim()).unwrap_or("");
        let f_val = sec.get("F").map(|s| s.trim()).unwrap_or("_TAG");
        let p1 = sec.get("1").cloned().unwrap_or_default();
        let p2 = sec.get("2").cloned().unwrap_or_default();
        let p3 = sec.get("3").cloned().unwrap_or_default();
        let p4 = sec.get("4").cloned().unwrap_or_default();
        let p5 = sec.get("5").cloned().unwrap_or_default();

        match t_val.to_ascii_lowercase().as_str() {
            "1" | "case conversion" => {
                let mode = match p1.trim() {
                    "1" => CaseMode::Upper,
                    "2" => CaseMode::Lower,
                    "3" => CaseMode::SentenceCase,
                    _ => CaseMode::TitleCase,
                };
                if p2.trim().is_empty() {
                    actions.push(BatchAction::ChangeCase {
                        target: parse_mta_target(f_val),
                        mode,
                    });
                } else {
                    actions.push(BatchAction::ChangeCaseCustom {
                        target: parse_mta_target(f_val),
                        mode,
                        word_delimiters: p2,
                        preserve_uppercase: false,
                        sentence_first_only: false,
                    });
                }
            }
            "2" | "replace" => {
                actions.push(BatchAction::SimpleReplace {
                    target: parse_mta_target(f_val),
                    find: p1,
                    replace: p2,
                    case_sensitive: p4.trim() == "1",
                    whole_words: p3.trim() == "1",
                });
            }
            "3" | "convert codepage" => {
                actions.push(BatchAction::ConvertCodepage {
                    target: parse_mta_target(f_val),
                    codepage: if p1.is_empty() { "windows-1250".to_string() } else { p1 },
                });
            }
            "4" | "replace with regular expression" => {
                actions.push(BatchAction::RegexReplace {
                    target: parse_mta_target(f_val),
                    pattern: p1,
                    replacement: p2,
                    case_insensitive: p3.trim() != "1",
                    whole_words: p4.trim() == "1",
                });
            }
            "5" | "format value" => {
                actions.push(BatchAction::FormatAnyField {
                    field_name: f_val.to_ascii_uppercase(),
                    template: p1,
                    pad_track: true,
                });
            }
            "7" | "guess values" => {
                actions.push(BatchAction::GuessValues {
                    source_template: p1,
                    target_pattern: p2,
                });
            }
            "8" | "merge duplicate fields" => {
                actions.push(BatchAction::MergeDuplicateFields {
                    field_name: f_val.to_ascii_uppercase(),
                    separator: p1,
                    remove_duplicates: p2.trim() == "1",
                });
            }
            "9" | "remove fields" => {
                let fields: Vec<String> = p1
                    .split(';')
                    .map(|s| s.trim().to_ascii_uppercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                actions.push(BatchAction::RemoveFields { fields });
            }
            "10" | "remove fields except" => {
                let keep_fields: Vec<String> = p1
                    .split(';')
                    .map(|s| s.trim().to_ascii_uppercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                actions.push(BatchAction::RemoveFieldsExcept { keep_fields });
            }
            "11" | "split field by separator" => {
                actions.push(BatchAction::SplitFieldBySeparator {
                    field_name: f_val.to_ascii_uppercase(),
                    separator: p1,
                });
            }
            "12" | "import cover from file" => {
                actions.push(BatchAction::Cover(CoverBatchAction::ImportFromFile {
                    pattern: p1,
                    pic_type: CoverKind::Front,
                    delete_existing: p2.trim() == "1",
                }));
            }
            "13" | "export cover to file" => {
                actions.push(BatchAction::Cover(CoverBatchAction::ExportToFile {
                    pattern: p1,
                    filter_kind: None,
                    export_all: p3.trim() == "1",
                    overwrite_mode: match p2.trim() {
                        "1" => CoverExportOverwrite::Overwrite,
                        "2" => CoverExportOverwrite::Skip,
                        _ => CoverExportOverwrite::Rename,
                    },
                    skip_duplicates: p4.trim() == "1",
                }));
            }
            "14" | "import text file" => {
                actions.push(BatchAction::ImportTextFile {
                    target_field: f_val.to_ascii_uppercase(),
                    file_pattern: p1,
                });
            }
            "15" | "export" => {
                actions.push(BatchAction::ExportStep {
                    script: p1,
                    output_path_pattern: p2,
                    append: p3.trim() == "1",
                    one_file_per_dir: p4.trim() == "1",
                });
            }
            "16" | "generate playlists" => {
                actions.push(BatchAction::GeneratePlaylistStep {
                    template_path: p1,
                    format: PlaylistFormat::M3u8,
                    relative_paths: true,
                    title_template: if p2.is_empty() {
                        "%artist% - %title%".to_string()
                    } else {
                        p2
                    },
                    sort_pattern: p3,
                    no_create_dirs: p4.trim() == "1",
                });
            }
            "17" | "adjust cover" => {
                let max_dim = p1.trim().parse::<u32>().ok().filter(|&v| v > 0);
                let target_format = match p2.trim().to_ascii_lowercase().as_str() {
                    "png" => CoverTargetFormat::Png,
                    "jpeg" | "jpg" => CoverTargetFormat::Jpeg,
                    _ => CoverTargetFormat::KeepOriginal,
                };
                let quality = p3.trim().parse::<u8>().unwrap_or(90).clamp(10, 100);
                let max_size_kb = p5.trim().parse::<u32>().ok().filter(|&v| v > 0);
                actions.push(BatchAction::Cover(CoverBatchAction::AdjustCover {
                    max_dim,
                    target_format,
                    quality,
                    max_size_kb,
                    filter_kind: None,
                }));
            }
            "18" | "set cover properties" => {
                let pic_type = CoverKind::ALL
                    .into_iter()
                    .find(|k| k.label().eq_ignore_ascii_case(p1.trim()))
                    .unwrap_or(CoverKind::Front);
                let update_type = !p1.trim().is_empty();
                let description = (!p2.is_empty()).then_some(p2);
                actions.push(BatchAction::Cover(CoverBatchAction::SetCoverProperties {
                    pic_type,
                    description,
                    update_type,
                    filter_kind: None,
                }));
            }
            _ => {}
        }
    }

    if actions.is_empty() {
        return Err("No recognized Mp3tag actions found in .mta file.".to_string());
    }
    Ok(ActionGroup {
        name: name.to_string(),
        actions,
        enabled: true,
        disabled_steps: Vec::new(),
    })
}

/// Serializes an `ActionGroup` into Mp3tag `.mta` INI format.
pub fn format_mta_ini(group: &ActionGroup) -> String {
    let mut out = String::new();
    for (idx, act) in group.actions.iter().enumerate() {
        out.push_str(&format!("[#{idx}]\n"));
        match act {
            BatchAction::ChangeCase { target, mode } => {
                let m = match mode {
                    CaseMode::TitleCase => 0,
                    CaseMode::Upper => 1,
                    CaseMode::Lower => 2,
                    CaseMode::SentenceCase => 3,
                };
                out.push_str(&format!("T=1\nF={}\n1={m}\n", format_mta_target(target)));
            }
            BatchAction::ChangeCaseCustom { target, mode, word_delimiters, .. } => {
                let m = match mode {
                    CaseMode::TitleCase => 0,
                    CaseMode::Upper => 1,
                    CaseMode::Lower => 2,
                    CaseMode::SentenceCase => 3,
                };
                out.push_str(&format!(
                    "T=1\nF={}\n1={m}\n2={word_delimiters}\n",
                    format_mta_target(target)
                ));
            }
            BatchAction::SimpleReplace {
                target,
                find,
                replace,
                case_sensitive,
                whole_words,
            } => {
                out.push_str(&format!(
                    "T=2\nF={}\n1={find}\n2={replace}\n3={}\n4={}\n",
                    format_mta_target(target),
                    u8::from(*whole_words),
                    u8::from(*case_sensitive)
                ));
            }
            BatchAction::ConvertCodepage { target, codepage } => {
                out.push_str(&format!(
                    "T=3\nF={}\n1={codepage}\n",
                    format_mta_target(target)
                ));
            }
            BatchAction::RegexReplace {
                target,
                pattern,
                replacement,
                case_insensitive,
                whole_words,
            } => {
                out.push_str(&format!(
                    "T=4\nF={}\n1={pattern}\n2={replacement}\n3={}\n4={}\n",
                    format_mta_target(target),
                    u8::from(!*case_insensitive),
                    u8::from(*whole_words)
                ));
            }
            BatchAction::FormatField { target, template, .. } => {
                out.push_str(&format!("T=5\nF={}\n1={template}\n", target.canonical_name()));
            }
            BatchAction::FormatAnyField { field_name, template, .. } => {
                out.push_str(&format!("T=5\nF={field_name}\n1={template}\n"));
            }
            BatchAction::GuessValues {
                source_template,
                target_pattern,
            } => {
                out.push_str(&format!("T=7\n1={source_template}\n2={target_pattern}\n"));
            }
            BatchAction::MergeDuplicateFields {
                field_name,
                separator,
                remove_duplicates,
            } => {
                out.push_str(&format!(
                    "T=8\nF={field_name}\n1={separator}\n2={}\n",
                    u8::from(*remove_duplicates)
                ));
            }
            BatchAction::RemoveFields { fields } => {
                out.push_str(&format!("T=9\n1={}\n", fields.join("; ")));
            }
            BatchAction::RemoveFieldsExcept { keep_fields } => {
                out.push_str(&format!("T=10\n1={}\n", keep_fields.join("; ")));
            }
            BatchAction::SplitFieldBySeparator {
                field_name,
                separator,
            } => {
                out.push_str(&format!("T=11\nF={field_name}\n1={separator}\n"));
            }
            BatchAction::RemoveDuplicateFields { field_name } => {
                let f = field_name.as_deref().unwrap_or("_TAG");
                out.push_str(&format!("T=6\nF={f}\n"));
            }
            BatchAction::ImportTextFile {
                target_field,
                file_pattern,
            } => {
                out.push_str(&format!("T=14\nF={target_field}\n1={file_pattern}\n"));
            }
            BatchAction::ExportStep {
                script,
                output_path_pattern,
                append,
                one_file_per_dir,
            } => {
                out.push_str(&format!(
                    "T=15\n1={script}\n2={output_path_pattern}\n3={}\n4={}\n",
                    u8::from(*append),
                    u8::from(*one_file_per_dir)
                ));
            }
            BatchAction::GeneratePlaylistStep {
                template_path,
                title_template,
                sort_pattern,
                no_create_dirs,
                ..
            } => {
                out.push_str(&format!(
                    "T=16\n1={template_path}\n2={title_template}\n3={sort_pattern}\n4={}\n",
                    u8::from(*no_create_dirs)
                ));
            }
            BatchAction::Cover(CoverBatchAction::ImportFromFile {
                pattern,
                delete_existing,
                ..
            }) => {
                out.push_str(&format!(
                    "T=12\n1={pattern}\n2={}\n",
                    u8::from(*delete_existing)
                ));
            }
            BatchAction::Cover(CoverBatchAction::ExportToFile {
                pattern,
                export_all,
                overwrite_mode,
                skip_duplicates,
                ..
            }) => {
                let ow = match overwrite_mode {
                    CoverExportOverwrite::Rename => 0,
                    CoverExportOverwrite::Overwrite => 1,
                    CoverExportOverwrite::Skip => 2,
                };
                out.push_str(&format!(
                    "T=13\n1={pattern}\n2={ow}\n3={}\n4={}\n",
                    u8::from(*export_all),
                    u8::from(*skip_duplicates)
                ));
            }
            BatchAction::Cover(CoverBatchAction::AdjustCover {
                max_dim,
                target_format,
                quality,
                max_size_kb,
                ..
            }) => {
                let fmt = match target_format {
                    CoverTargetFormat::KeepOriginal => "keep",
                    CoverTargetFormat::Jpeg => "jpeg",
                    CoverTargetFormat::Png => "png",
                };
                out.push_str(&format!(
                    "T=17\n1={}\n2={fmt}\n3={quality}\n5={}\n",
                    max_dim.unwrap_or(0),
                    max_size_kb.unwrap_or(0)
                ));
            }
            BatchAction::Cover(CoverBatchAction::SetCoverProperties {
                pic_type,
                description,
                update_type,
                ..
            }) => {
                let pt = if *update_type { pic_type.label() } else { "" };
                let desc = description.as_deref().unwrap_or("");
                out.push_str(&format!("T=18\n1={pt}\n2={desc}\n"));
            }
            BatchAction::TrimWhitespace { target, .. } => {
                out.push_str(&format!(
                    "T=5\nF={}\n1=$trim(%{}%)\n",
                    format_mta_target(target),
                    format_mta_target(target).to_ascii_lowercase()
                ));
            }
        }
        out.push('\n');
    }
    out
}
