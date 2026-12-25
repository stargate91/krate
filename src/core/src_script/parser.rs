use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SrcScriptDef {
    pub name: String,
    pub based_on: String,
    pub index_url: String,
    pub album_url: String,
    pub word_separator: String,
    pub index_format: String,
    pub search_by: Vec<(String, String)>,
    pub settings_defs: Vec<(String, String, String)>,
    pub user_agent: String,
    pub parser_index: String,
    pub parser_album: String,
}

pub fn parse_src_file(content: &str) -> Result<SrcScriptDef, String> {
    parse_src_file_with_dir(content, None)
}

pub fn parse_src_file_with_dir(
    content: &str,
    base_dir: Option<&Path>,
) -> Result<SrcScriptDef, String> {
    let mut visited = HashSet::new();
    let expanded = expand_src_includes(content, base_dir, &mut visited);
    parse_src_expanded(&expanded)
}

fn expand_src_includes(
    content: &str,
    base_dir: Option<&Path>,
    visited: &mut HashSet<PathBuf>,
) -> String {
    let mut out = String::with_capacity(content.len());
    for raw in content.lines() {
        let trimmed = raw.trim().trim_start_matches('\u{FEFF}');
        if trimmed.starts_with('[')
            && let Some(close) = trimmed.find(']')
            && trimmed[1..close].trim().eq_ignore_ascii_case("include")
            && let Some(dir) = base_dir
        {
            let rel = trimmed[close + 1..].trim().trim_start_matches('=').trim();
            let inc_path = dir.join(rel);
            let canon = std::fs::canonicalize(&inc_path).unwrap_or_else(|_| inc_path.clone());
            if !rel.is_empty()
                && visited.insert(canon)
                && let Ok(inc_text) = std::fs::read_to_string(&inc_path)
            {
                let sub = expand_src_includes(&inc_text, inc_path.parent(), visited);
                out.push_str(&sub);
                out.push('\n');
            }
            continue;
        }
        out.push_str(raw);
        out.push('\n');
    }
    out
}

fn parse_src_expanded(content: &str) -> Result<SrcScriptDef, String> {
    let mut name = String::new();
    let mut based_on = String::new();
    let mut index_url = String::new();
    let mut album_url = String::new();
    let mut word_separator = "+".to_string();
    let mut index_format = "%_url%|%album%|%artist%|%year%".to_string();
    let mut search_by = Vec::new();
    let mut settings_defs = Vec::new();
    let mut user_agent = "Krate/0.1.0".to_string();
    let mut parser_index = String::new();
    let mut parser_album = String::new();

    #[derive(Clone, Copy)]
    enum Section {
        None,
        Index,
        Album,
        Settings,
    }
    let mut cur_sec = Section::None;

    for raw in content.lines() {
        let trimmed = raw.trim().trim_start_matches('\u{FEFF}');
        if trimmed.starts_with('#') {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("[parserscriptindex]") {
            cur_sec = Section::Index;
            continue;
        }
        if lower.starts_with("[parserscriptalbum]") {
            cur_sec = Section::Album;
            continue;
        }
        if lower.starts_with("[settings]") || lower.starts_with("[usersettings]") {
            cur_sec = Section::Settings;
            continue;
        }
        if trimmed.starts_with('[')
            && let Some(close) = trimmed.find(']')
        {
            let key = trimmed[1..close].trim().to_ascii_lowercase();
            let val = trimmed[close + 1..].trim().trim_start_matches('=').trim();
            cur_sec = Section::None;
            match key.as_str() {
                "name" => name = val.to_string(),
                "basedon" => based_on = val.to_string(),
                "indexurl" => index_url = val.to_string(),
                "albumurl" => album_url = val.to_string(),
                "wordseparator" => word_separator = val.to_string(),
                "indexformat" => index_format = val.to_string(),
                "useragent" if !val.is_empty() => user_agent = val.to_string(),
                "searchby" => {
                    let parts: Vec<&str> = val.split("||").collect();
                    let label = parts.first().copied().unwrap_or("Query").trim().to_string();
                    let tpl = parts.last().copied().unwrap_or("%s").trim().to_string();
                    search_by.push((label, tpl));
                }
                _ => {}
            }
            continue;
        }
        match cur_sec {
            Section::Index => {
                parser_index.push_str(raw);
                parser_index.push('\n');
            }
            Section::Album => {
                parser_album.push_str(raw);
                parser_album.push('\n');
            }
            Section::Settings => {
                if let Some((k, v)) = trimmed.split_once('=') {
                    settings_defs.push((
                        k.trim().to_string(),
                        k.trim().to_string(),
                        v.trim().to_string(),
                    ));
                }
            }
            Section::None => {}
        }
    }

    if name.is_empty() {
        return Err("Missing [Name] in .src file.".to_string());
    }
    Ok(SrcScriptDef {
        name,
        based_on,
        index_url,
        album_url,
        word_separator,
        index_format,
        search_by,
        settings_defs,
        user_agent,
        parser_index,
        parser_album,
    })
}

pub fn load_src_scripts(dir: &Path) -> Vec<SrcScriptDef> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(dir_path) = p.parent()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("src"))
                && let Ok(text) = std::fs::read_to_string(&p)
                && let Ok(def) = parse_src_file_with_dir(&text, Some(dir_path))
            {
                out.push(def);
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

