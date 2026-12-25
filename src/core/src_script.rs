use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use regex::RegexBuilder;
use serde_json::Value;

use crate::core::model::CoverArt;
use crate::core::musicbrainz::{
    MbReleaseDetail, MbReleaseSummary, MbTrackEntry, build_agent, encode_query_component,
};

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

pub fn parse_src_file_with_dir(content: &str, base_dir: Option<&Path>) -> Result<SrcScriptDef, String> {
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
        if trimmed.starts_with('[') && let Some(close) = trimmed.find(']') {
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
                    settings_defs.push((k.trim().to_string(), k.trim().to_string(), v.trim().to_string()));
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

fn tokenize_cmd_args(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '"' {
            chars.next();
            let mut s = String::new();
            while let Some(c) = chars.next() {
                if c == '\\'
                    && let Some(&next) = chars.peek()
                    && (next == '"' || next == '\\')
                {
                    s.push(next);
                    chars.next();
                    continue;
                }
                if c == '"' {
                    break;
                }
                s.push(c);
            }
            out.push(s);
        } else {
            let mut s = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                s.push(c);
                chars.next();
            }
            out.push(s);
        }
    }
    out
}

#[derive(Debug, Clone)]
enum JsonScope {
    Array {
        items: Vec<Value>,
        idx: usize,
        start_pc: usize,
    },
    Object {
        value: Value,
    },
}

fn active_json_node<'a>(stack: &'a [JsonScope], root: &'a Option<Value>) -> Option<&'a Value> {
    if let Some(top) = stack.last() {
        match top {
            JsonScope::Array { items, idx, .. } => items.get(*idx),
            JsonScope::Object { value } => Some(value),
        }
    } else {
        root.as_ref()
    }
}

fn decode_html_entities(s: &str) -> String {
    let mut out = s
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ");
    if let Ok(re_dec) = RegexBuilder::new(r"&#(\d+);").build() {
        out = re_dec
            .replace_all(&out, |caps: &regex::Captures| {
                caps[1]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| caps[0].to_string())
            })
            .into_owned();
    }
    if let Ok(re_hex) = RegexBuilder::new(r"&#[xX]([0-9a-fA-F]+);").build() {
        out = re_hex
            .replace_all(&out, |caps: &regex::Captures| {
                u32::from_str_radix(&caps[1], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| caps[0].to_string())
            })
            .into_owned();
    }
    out
}

fn url_decode_str(s: &str) -> String {
    let mut bytes = Vec::with_capacity(s.len());
    let raw = s.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'+' {
            bytes.push(b' ');
            i += 1;
        } else if raw[i] == b'%'
            && i + 2 < raw.len()
            && let Ok(h1) = std::str::from_utf8(&raw[i + 1..i + 3])
            && let Ok(b) = u8::from_str_radix(h1, 16)
        {
            bytes.push(b);
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn apply_src_settings_placeholders(
    raw: &str,
    settings: &HashMap<String, String>,
) -> String {
    let mut out = raw.to_string();
    for (k, v) in settings {
        out = out.replace(&format!("#{k}#"), v);
        out = out.replace(&format!("%{k}%"), v);
    }
    out
}

pub fn execute_src_script(script: &str, input: &str) -> HashMap<String, String> {
    execute_src_script_with_debug(script, input, None)
}

pub fn execute_src_script_with_debug(
    script: &str,
    input: &str,
    debug_dir: Option<&Path>,
) -> HashMap<String, String> {
    execute_src_script_with_options(script, input, debug_dir, &HashMap::new())
}

pub fn execute_src_script_with_options(
    script: &str,
    input: &str,
    debug_dir: Option<&Path>,
    settings_overrides: &HashMap<String, String>,
) -> HashMap<String, String> {
    let expanded_script = apply_src_settings_placeholders(script, settings_overrides);
    let script = expanded_script.as_str();
    let mut lines: Vec<String> = input.lines().map(|l| l.to_string()).collect();
    let mut cur_line: usize = 0;
    let mut cur_col: usize = 0;
    let mut current_output = "output".to_string();
    let mut outputs: HashMap<String, String> = HashMap::new();
    let mut json_mode = false;
    let json_root: Option<Value> = serde_json::from_str(input).ok();
    let mut json_stack: Vec<JsonScope> = Vec::new();
    let mut debug_log_path: Option<std::path::PathBuf> = None;

    let cmds: Vec<String> = script
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    // Precompute block jump table for if*/else/endif and do/while
    let mut if_to_else: HashMap<usize, usize> = HashMap::new();
    let mut if_to_end: HashMap<usize, usize> = HashMap::new();
    let mut else_to_end: HashMap<usize, usize> = HashMap::new();
    let mut do_stack: Vec<usize> = Vec::new();
    let mut if_stack: Vec<(usize, Option<usize>)> = Vec::new();
    let mut while_to_do: HashMap<usize, usize> = HashMap::new();

    for (idx, c) in cmds.iter().enumerate() {
        let low = c.to_ascii_lowercase();
        let head = low.split_whitespace().next().unwrap_or("");
        match head {
            "if" | "ifnot" | "ifgreater" | "ifless" | "ifequal" | "iflonger" => {
                if_stack.push((idx, None));
            }
            "else" => {
                if let Some(top) = if_stack.last_mut() {
                    top.1 = Some(idx);
                    if_to_else.insert(top.0, idx);
                }
            }
            "endif" => {
                if let Some((start, else_idx)) = if_stack.pop() {
                    if_to_end.insert(start, idx);
                    if let Some(e) = else_idx {
                        else_to_end.insert(e, idx);
                    }
                }
            }
            "do" => do_stack.push(idx),
            "while" => {
                if let Some(d) = do_stack.pop() {
                    while_to_do.insert(idx, d);
                }
            }
            _ => {}
        }
    }

    let current_slice_of = |ls: &[String], cl: usize, cc: usize| -> String {
        if let Some(line) = ls.get(cl) {
            let safe = cc.min(line.len());
            line[safe..].to_string()
        } else {
            String::new()
        }
    };

    let json_val_to_string = |v: &Value| -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => String::new(),
        }
    };

    let mut pc = 0usize;
    let mut steps = 0usize;
    const MAX_STEPS: usize = 50_000;

    let html_tag_re = RegexBuilder::new(r"<[^>]+>").build().ok();
    while pc < cmds.len() && steps < MAX_STEPS {
        steps += 1;
        let parts = tokenize_cmd_args(&cmds[pc]);
        if parts.is_empty() {
            pc += 1;
            continue;
        }
        let op = parts[0].to_ascii_lowercase();
        let arg1 = parts.get(1).map(String::as_str).unwrap_or("");
        let arg2 = parts.get(2).map(String::as_str).unwrap_or("");
        let arg3 = parts.get(3).map(String::as_str).unwrap_or("");

        if let Some(ref log_p) = debug_log_path {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_p) {
                let _ = writeln!(f, "[{pc}] L{}:C{} {}", cur_line + 1, cur_col, cmds[pc]);
            }
        }

        match op.as_str() {
            "debug" => {
                if arg1.eq_ignore_ascii_case("on")
                    && let Some(dir) = debug_dir
                {
                    let fname = Path::new(if arg2.is_empty() { "debug.out" } else { arg2 })
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("debug.out");
                    let _ = std::fs::create_dir_all(dir);
                    debug_log_path = Some(dir.join(fname));
                } else {
                    debug_log_path = None;
                }
            }
            "debugwriteinput" => {
                if let Some(dir) = debug_dir {
                    let fname = Path::new(if arg1.is_empty() { "debug-input.out" } else { arg1 })
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("debug-input.out");
                    let _ = std::fs::create_dir_all(dir);
                    let _ = std::fs::write(dir.join(fname), input);
                }
            }
            "outputto" => {
                if !arg1.is_empty() {
                    current_output = arg1.to_ascii_uppercase();
                }
            }
            "set" => {
                if !arg1.is_empty() {
                    let key = arg1.to_ascii_uppercase();
                    if arg2.is_empty() {
                        outputs.remove(&key);
                    } else {
                        outputs.insert(key, arg2.to_string());
                    }
                }
            }
            "appendoutput" => {
                let val = outputs
                    .get(&arg1.to_ascii_uppercase())
                    .cloned()
                    .unwrap_or_default();
                outputs.entry(current_output.clone()).or_default().push_str(&val);
            }
            "say" => {
                outputs.entry(current_output.clone()).or_default().push_str(arg1);
            }
            "saynewline" => {
                outputs.entry(current_output.clone()).or_default().push('\n');
            }
            "sayoutput" => {
                let val = outputs
                    .get(&arg1.to_ascii_uppercase())
                    .cloned()
                    .unwrap_or_default();
                outputs.entry(current_output.clone()).or_default().push_str(&val);
            }
            "sayrest" | "sayuntilnl" => {
                let s = current_slice_of(&lines, cur_line, cur_col);
                outputs.entry(current_output.clone()).or_default().push_str(&s);
                cur_col = lines.get(cur_line).map(|l| l.len()).unwrap_or(0);
            }
            "sayuntil" => {
                let s = current_slice_of(&lines, cur_line, cur_col);
                if let Some(pos) = s.find(arg1) {
                    outputs
                        .entry(current_output.clone())
                        .or_default()
                        .push_str(&s[..pos]);
                    cur_col += pos + arg1.len();
                } else {
                    outputs.entry(current_output.clone()).or_default().push_str(&s);
                    cur_col = lines.get(cur_line).map(|l| l.len()).unwrap_or(0);
                }
            }
            "sayuntilml" => {
                let mut acc = String::new();
                while cur_line < lines.len() {
                    let s = current_slice_of(&lines, cur_line, cur_col);
                    if let Some(pos) = s.find(arg1) {
                        acc.push_str(&s[..pos]);
                        cur_col += pos + arg1.len();
                        break;
                    } else {
                        acc.push_str(&s);
                        acc.push('\n');
                        cur_line += 1;
                        cur_col = 0;
                    }
                }
                outputs.entry(current_output.clone()).or_default().push_str(&acc);
            }
            "saynext" => {
                let s = current_slice_of(&lines, cur_line, cur_col);
                let delims = if arg1.is_empty() { " \t<\"" } else { arg1 };
                let end_pos = s
                    .char_indices()
                    .find(|&(_, ch)| delims.contains(ch))
                    .map(|(i, _)| i)
                    .unwrap_or(s.len());
                outputs
                    .entry(current_output.clone())
                    .or_default()
                    .push_str(&s[..end_pos]);
                cur_col += end_pos;
            }
            "saynchars" => {
                let n: usize = arg1.parse().unwrap_or(0);
                let s = current_slice_of(&lines, cur_line, cur_col);
                let taken: String = s.chars().take(n).collect();
                cur_col += taken.len();
                outputs.entry(current_output.clone()).or_default().push_str(&taken);
            }
            "sayregexp" => {
                let s = current_slice_of(&lines, cur_line, cur_col);
                if let Ok(re) = RegexBuilder::new(arg1).build()
                    && let Some(m) = re.find(&s)
                {
                    let out = if arg2.is_empty() {
                        m.as_str().to_string()
                    } else {
                        re.replace(m.as_str(), arg2).into_owned()
                    };
                    outputs.entry(current_output.clone()).or_default().push_str(&out);
                    cur_col += m.end();
                }
            }
            "findline" => {
                let start = cur_line;
                if let Some(found) = (start..lines.len()).find(|&i| lines[i].contains(arg1)) {
                    cur_line = found;
                    cur_col = 0;
                } else {
                    cur_line = lines.len();
                    cur_col = 0;
                }
            }
            "findinline" => {
                let s = current_slice_of(&lines, cur_line, cur_col);
                if let Some(pos) = s.find(arg1) {
                    cur_col += pos + arg1.len();
                }
            }
            "findinlineml" => {
                while cur_line < lines.len() {
                    let s = current_slice_of(&lines, cur_line, cur_col);
                    if let Some(pos) = s.find(arg1) {
                        cur_col += pos + arg1.len();
                        break;
                    }
                    cur_line += 1;
                    cur_col = 0;
                }
            }
            "joinuntil" => {
                if cur_line < lines.len() {
                    let mut end = cur_line;
                    while end + 1 < lines.len() && !lines[end].contains(arg1) {
                        end += 1;
                    }
                    if end > cur_line {
                        let merged = lines[cur_line..=end].join(" ");
                        lines.splice(cur_line..=end, std::iter::once(merged));
                    }
                }
            }
            "joinlines" => {
                let count: usize = arg1.parse().unwrap_or(1).max(1);
                if cur_line < lines.len() {
                    let end = (cur_line + count - 1).min(lines.len() - 1);
                    if end > cur_line {
                        let merged = lines[cur_line..=end].join(" ");
                        lines.splice(cur_line..=end, std::iter::once(merged));
                    }
                }
            }
            "moveline" => {
                let delta: isize = arg1.parse().unwrap_or(0);
                cur_line = (cur_line as isize + delta).clamp(0, lines.len() as isize) as usize;
                cur_col = 0;
            }
            "movechar" | "skipchars" => {
                let delta: isize = arg1.parse().unwrap_or(0);
                let line_len = lines.get(cur_line).map(|l| l.len()).unwrap_or(0);
                cur_col = (cur_col as isize + delta).clamp(0, line_len as isize) as usize;
            }
            "gotoline" => {
                let target: usize = arg1.parse::<usize>().unwrap_or(1).saturating_sub(1);
                cur_line = target.min(lines.len());
                cur_col = 0;
            }
            "unspace" => {
                if let Some(line) = lines.get(cur_line) {
                    let s = &line[cur_col.min(line.len())..];
                    let ws = s.len() - s.trim_start().len();
                    cur_col += ws;
                }
            }
            "urlencode" => {
                if let Some(val) = outputs.get_mut(&current_output) {
                    *val = encode_query_component(val);
                }
            }
            "urldecode" => {
                if let Some(val) = outputs.get_mut(&current_output) {
                    *val = url_decode_str(val);
                }
            }
            "unescape" => {
                if let Some(val) = outputs.get_mut(&current_output) {
                    *val = decode_html_entities(val);
                }
            }
            "html2txt" => {
                if let Some(val) = outputs.get_mut(&current_output) {
                    let stripped = if let Some(ref re) = html_tag_re {
                        re.replace_all(val, "").into_owned()
                    } else {
                        val.clone()
                    };
                    *val = decode_html_entities(&stripped);
                }
            }
            "killtag" => {
                if let Some(val) = outputs.get_mut(&current_output) {
                    if arg1 == "*" || arg1.is_empty() {
                        if let Some(ref re) = html_tag_re {
                            *val = re.replace_all(val, "").into_owned();
                        }
                    } else if let Ok(re) =
                        RegexBuilder::new(&format!(r"</?{}\b[^>]*>", regex::escape(arg1)))
                            .case_insensitive(true)
                            .build()
                    {
                        *val = re.replace_all(val, "").into_owned();
                    }
                }
            }
            "replace" => {
                if let Some(val) = outputs.get_mut(&current_output) {
                    *val = val.replace(arg1, arg2);
                }
            }
            "regexpreplace" => {
                if let Some(val) = outputs.get_mut(&current_output)
                    && let Ok(re) = RegexBuilder::new(arg1).build()
                {
                    *val = re.replace_all(val, arg2).into_owned();
                }
            }
            "json" => {
                json_mode = arg1.eq_ignore_ascii_case("on");
            }
            "json_select" => {
                if json_mode
                    && let Some(node) = active_json_node(&json_stack, &json_root)
                    && let Some(v) = node.get(arg1)
                {
                    outputs
                        .entry(current_output.clone())
                        .or_default()
                        .push_str(&json_val_to_string(v));
                }
            }
            "json_select_array" => {
                if json_mode
                    && let Some(node) = active_json_node(&json_stack, &json_root)
                    && let Some(arr) = node.get(arg1).and_then(|v| v.as_array())
                {
                    let idx_1: usize = arg2.parse().unwrap_or(1).max(1);
                    if let Some(v) = arr.get(idx_1 - 1) {
                        outputs
                            .entry(current_output.clone())
                            .or_default()
                            .push_str(&json_val_to_string(v));
                    }
                }
            }
            "json_select_many" => {
                if json_mode
                    && let Some(node) = active_json_node(&json_stack, &json_root)
                    && let Some(arr) = node.get(arg1).and_then(|v| v.as_array())
                {
                    let sep = if arg3.is_empty() { ", " } else { arg3 };
                    let vals: Vec<String> = arr
                        .iter()
                        .filter_map(|item| {
                            if arg2.is_empty() {
                                let s = json_val_to_string(item);
                                (!s.is_empty()).then_some(s)
                            } else {
                                item.get(arg2)
                                    .map(json_val_to_string)
                                    .filter(|s| !s.is_empty())
                            }
                        })
                        .collect();
                    outputs
                        .entry(current_output.clone())
                        .or_default()
                        .push_str(&vals.join(sep));
                }
            }
            "json_select_object" => {
                if json_mode
                    && let Some(node) = active_json_node(&json_stack, &json_root)
                    && let Some(obj) = node.get(arg1)
                {
                    json_stack.push(JsonScope::Object { value: obj.clone() });
                }
            }
            "json_unselect_object" => {
                if matches!(json_stack.last(), Some(JsonScope::Object { .. })) {
                    json_stack.pop();
                }
            }
            "json_foreach" | "json_foreach_reverse" => {
                if json_mode
                    && let Some(node) = active_json_node(&json_stack, &json_root)
                    && let Some(arr) = node.get(arg1).and_then(|v| v.as_array())
                    && !arr.is_empty()
                {
                    let mut items = arr.clone();
                    if op == "json_foreach_reverse" {
                        items.reverse();
                    }
                    json_stack.push(JsonScope::Array {
                        items,
                        idx: 0,
                        start_pc: pc,
                    });
                } else {
                    // Skip to matching json_foreach_end
                    let mut depth = 1usize;
                    while pc + 1 < cmds.len() && depth > 0 {
                        pc += 1;
                        let low = cmds[pc].to_ascii_lowercase();
                        if low.starts_with("json_foreach ") || low.starts_with("json_foreach_reverse ") {
                            depth += 1;
                        } else if low == "json_foreach_end" {
                            depth -= 1;
                        }
                    }
                }
            }
            "json_foreach_end" => {
                if let Some(JsonScope::Array { idx, items, start_pc }) = json_stack.last_mut() {
                    if *idx + 1 < items.len() {
                        *idx += 1;
                        pc = *start_pc + 1;
                        continue;
                    } else {
                        json_stack.pop();
                    }
                }
            }
            "json_foreach_counter" => {
                if let Some(JsonScope::Array { idx, .. }) = json_stack.last() {
                    outputs
                        .entry(current_output.clone())
                        .or_default()
                        .push_str(&(*idx + 1).to_string());
                }
            }
            "if" | "ifnot" | "ifgreater" | "ifless" | "ifequal" | "iflonger" => {
                let s = current_slice_of(&lines, cur_line, cur_col);
                let take_then = match op.as_str() {
                    "if" => s.contains(arg1),
                    "ifnot" => !s.contains(arg1),
                    "ifequal" => s.trim() == arg1,
                    "iflonger" => {
                        let n = arg1.parse::<usize>().unwrap_or(0);
                        s.chars().count() > n
                    }
                    "ifgreater" => {
                        let n = arg1.parse::<i64>().unwrap_or(0);
                        let lhs = s
                            .split(|c: char| !c.is_ascii_digit() && c != '-')
                            .find(|p| !p.is_empty())
                            .and_then(|p| p.parse::<i64>().ok())
                            .unwrap_or(0);
                        lhs > n
                    }
                    "ifless" => {
                        let n = arg1.parse::<i64>().unwrap_or(0);
                        let lhs = s
                            .split(|c: char| !c.is_ascii_digit() && c != '-')
                            .find(|p| !p.is_empty())
                            .and_then(|p| p.parse::<i64>().ok())
                            .unwrap_or(0);
                        lhs < n
                    }
                    _ => false,
                };
                if !take_then {
                    if let Some(&else_pc) = if_to_else.get(&pc) {
                        pc = else_pc + 1;
                        continue;
                    } else if let Some(&end_pc) = if_to_end.get(&pc) {
                        pc = end_pc + 1;
                        continue;
                    }
                }
            }
            "else" => {
                if let Some(&end_pc) = else_to_end.get(&pc) {
                    pc = end_pc + 1;
                    continue;
                }
            }
            "while" => {
                if let Some(&do_pc) = while_to_do.get(&pc)
                    && cur_line < lines.len()
                    && current_slice_of(&lines, cur_line, cur_col).contains(arg1)
                {
                    pc = do_pc + 1;
                    continue;
                }
            }
            _ => {}
        }
        pc += 1;
    }

    outputs
}

pub fn parse_src_index_output(def: &SrcScriptDef, body: &str) -> Vec<MbReleaseSummary> {
    parse_src_index_output_with_settings(def, body, &HashMap::new())
}

pub fn parse_src_index_output_with_settings(
    def: &SrcScriptDef,
    body: &str,
    settings: &HashMap<String, String>,
) -> Vec<MbReleaseSummary> {
    let outputs = execute_src_script_with_options(&def.parser_index, body, None, settings);
    let raw = outputs
        .get("OUTPUT")
        .or_else(|| outputs.values().next())
        .map(String::as_str)
        .unwrap_or("");
    let fmt_cols: Vec<String> = def
        .index_format
        .split('|')
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();

    let mut results = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let cells: Vec<&str> = l.split('|').collect();
        let mut id = String::new();
        let mut title = String::new();
        let mut artist = String::new();
        let mut date = String::new();
        let mut country = String::new();
        let mut track_count = 0usize;
        let mut label = String::new();

        for (c_idx, col) in fmt_cols.iter().enumerate() {
            let val = cells.get(c_idx).copied().unwrap_or("").trim();
            match col.as_str() {
                "%_url%" => id = val.to_string(),
                "%album%" | "%title%" => title = val.to_string(),
                "%artist%" | "%albumartist%" => artist = val.to_string(),
                "%year%" | "%date%" => date = val.to_string(),
                "%country%" => country = val.to_string(),
                "%_tracks%" | "%tracks%" => track_count = val.parse().unwrap_or(0),
                "%publisher%" | "%label%" => label = val.to_string(),
                _ => {}
            }
        }
        if id.is_empty() && title.is_empty() {
            continue;
        }
        results.push(MbReleaseSummary {
            id,
            title,
            artist,
            date,
            country,
            track_count,
            score: (100usize.saturating_sub(idx * 2)) as u32,
            label,
            catalog_no: String::new(),
        });
    }
    results
}

pub fn parse_src_album_output(
    def: &SrcScriptDef,
    id: &str,
    body: &str,
) -> (MbReleaseDetail, Option<String>) {
    parse_src_album_output_with_settings(def, id, body, &HashMap::new())
}

pub fn parse_src_album_output_with_settings(
    def: &SrcScriptDef,
    id: &str,
    body: &str,
    settings: &HashMap<String, String>,
) -> (MbReleaseDetail, Option<String>) {
    let outputs = execute_src_script_with_options(&def.parser_album, body, None, settings);
    let get = |k: &str| outputs.get(k).map(|s| s.trim().to_string()).unwrap_or_default();
    let split_pipe = |k: &str| -> Vec<String> {
        outputs
            .get(k)
            .map(|s| s.split('|').map(|p| p.trim().to_string()).collect())
            .unwrap_or_default()
    };

    let album_title = get("ALBUM");
    let album_artist = {
        let aa = get("ALBUMARTIST");
        if aa.is_empty() { get("ARTIST") } else { aa }
    };
    let track_titles = split_pipe("TRACKS");
    let alt_titles = split_pipe("TITLE");
    let titles = if !track_titles.is_empty() && track_titles.iter().any(|t| !t.is_empty()) {
        track_titles
    } else {
        alt_titles
    };
    let artists = split_pipe("ARTIST");
    let lengths = split_pipe("_LENGTH");

    let track_total = titles.iter().filter(|t| !t.is_empty()).count();
    let mut tracks = Vec::new();
    for (idx, t_title) in titles.into_iter().enumerate() {
        if t_title.is_empty() {
            continue;
        }
        let tr_art = artists
            .get(idx)
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| album_artist.clone());
        let length_ms = lengths
            .get(idx)
            .and_then(|s| s.parse::<u64>().ok())
            .map(|v| if v < 10_000 { v * 1000 } else { v });
        tracks.push(MbTrackEntry {
            disc: 1,
            position: (idx + 1) as u32,
            total_in_disc: track_total,
            title: t_title,
            artist: tr_art,
            length_ms,
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        });
    }

    let cover_url = {
        let u = get("COVERURL");
        (!u.is_empty()).then_some(u)
    };

    let detail = MbReleaseDetail {
        id: id.to_string(),
        title: album_title,
        artist: album_artist,
        year: get("YEAR").chars().take(4).collect(),
        genre: get("GENRE"),
        label: get("PUBLISHER"),
        catalog_no: get("CATALOGNUMBER"),
        country: get("COUNTRY"),
        barcode: get("BARCODE"),
        release_type: get("MEDIATYPE"),
        mb_album_id: String::new(),
        mb_artist_id: String::new(),
        release_group_id: String::new(),
        tracks,
        disc_total: 1,
        credits: Vec::new(),
    };
    (detail, cover_url)
}

pub fn search_src_script(def: &SrcScriptDef, query: &str) -> Result<Vec<MbReleaseSummary>, String> {
    search_src_script_with_settings(def, query, &HashMap::new())
}

pub fn search_src_script_with_settings(
    def: &SrcScriptDef,
    query: &str,
    settings: &HashMap<String, String>,
) -> Result<Vec<MbReleaseSummary>, String> {
    let encoded = encode_query_component(query.trim()).replace('+', &def.word_separator);
    let url = apply_src_settings_placeholders(&def.index_url.replace("%s", &encoded), settings);
    let agent = build_agent();
    let body = agent
        .get(&url)
        .header("User-Agent", &def.user_agent)
        .call()
        .map_err(|e| format!("{} search failed: {e}", def.name))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("{} read error: {e}", def.name))?;
    Ok(parse_src_index_output_with_settings(def, &body, settings))
}

pub fn fetch_src_release(
    def: &SrcScriptDef,
    id: &str,
    fetch_cover: bool,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    fetch_src_release_with_settings(def, id, fetch_cover, &HashMap::new())
}

pub fn fetch_src_release_with_settings(
    def: &SrcScriptDef,
    id: &str,
    fetch_cover: bool,
    settings: &HashMap<String, String>,
) -> (Result<MbReleaseDetail, String>, Option<Result<CoverArt, String>>) {
    let raw_url = if id.starts_with("http://") || id.starts_with("https://") {
        id.to_string()
    } else if def.album_url.contains("%s") {
        def.album_url.replace("%s", id)
    } else {
        format!("{}{}", def.album_url, id)
    };
    let url = apply_src_settings_placeholders(&raw_url, settings);
    let agent = build_agent();
    let body = match agent
        .get(&url)
        .header("User-Agent", &def.user_agent)
        .call()
        .map_err(|e| format!("{} release fetch failed: {e}", def.name))
        .and_then(|r| {
            r.into_body()
                .read_to_string()
                .map_err(|e| format!("{} read error: {e}", def.name))
        }) {
        Ok(b) => b,
        Err(e) => return (Err(e), None),
    };
    let (detail, cover_url) = parse_src_album_output_with_settings(def, id, &body, settings);
    let cover = if fetch_cover && let Some(cu) = cover_url {
        Some(
            agent
                .get(&cu)
                .header("User-Agent", &def.user_agent)
                .call()
                .map_err(|e| format!("Cover fetch failed: {e}"))
                .and_then(|r| {
                    r.into_body()
                        .read_to_vec()
                        .map_err(|e| format!("Cover read error: {e}"))
                })
                .map(|bytes| {
                    let mime = match image::guess_format(&bytes) {
                        Ok(image::ImageFormat::Png) => "image/png",
                        Ok(image::ImageFormat::WebP) => "image/webp",
                        _ => "image/jpeg",
                    };
                    CoverArt::from_bytes(mime, bytes)
                }),
        )
    } else {
        None
    };
    (Ok(detail), cover)
}
