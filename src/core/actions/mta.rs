use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{ActionGroup, BatchAction, CaseMode, CoverBatchAction, CoverExportOverwrite, FieldTarget};
use crate::core::cover_ops::CoverTargetFormat;
use crate::core::export::PlaylistFormat;
use crate::core::model::{CoverKind, FieldKey};

pub fn default_actions_dir() -> PathBuf {
    if let Some(portable) = crate::core::platform::detect_portable_dir() {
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
