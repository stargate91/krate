use std::collections::HashMap;

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::online_http::{encode_query_component, json_get_value};
use crate::core::online_types::{MbReleaseDetail, MbReleaseSummary, MbTrackEntry};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Mp3tagSrcDef {
    pub name: String,
    pub based_on: String,
    pub index_url: String,
    pub album_url: String,
    pub search_by: String,
    pub index_format: String,
    pub encoding: String,
    pub word_separator: String,
    pub user_agent: String,
    pub parser_script_index: String,
    pub parser_script_album: String,
}

/// Parses an Mp3tag `.src` Web Source definition file.
pub fn parse_mp3tag_src(raw: &str, fallback_name: &str) -> Result<Mp3tagSrcDef, String> {
    let cleaned = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let mut def = Mp3tagSrcDef {
        name: fallback_name.to_string(),
        word_separator: "+".to_string(),
        encoding: "utf-8".to_string(),
        ..Default::default()
    };

    enum ActiveScript {
        None,
        Index,
        Album,
    }
    let mut active = ActiveScript::None;
    let mut index_lines = Vec::new();
    let mut album_lines = Vec::new();

    for line in cleaned.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix('[')
            && let Some((key, after)) = rest.split_once(']')
        {
            let k_lower = key.trim().to_ascii_lowercase();
            let val = after.trim().strip_prefix('=').unwrap_or("").trim();
            match k_lower.as_str() {
                "parserscriptindex" => {
                    active = ActiveScript::Index;
                    if !val.is_empty() && val != "..." {
                        index_lines.push(val.to_string());
                    }
                    continue;
                }
                "parserscriptalbum" => {
                    active = ActiveScript::Album;
                    if !val.is_empty() && val != "..." {
                        album_lines.push(val.to_string());
                    }
                    continue;
                }
                _ => {
                    active = ActiveScript::None;
                    match k_lower.as_str() {
                        "name" => def.name = val.to_string(),
                        "basedon" => def.based_on = val.to_string(),
                        "indexurl" => def.index_url = val.to_string(),
                        "albumurl" => def.album_url = val.to_string(),
                        "searchby" => def.search_by = val.to_string(),
                        "indexformat" => def.index_format = val.to_string(),
                        "encoding" => def.encoding = val.to_ascii_lowercase(),
                        "wordseparator" => def.word_separator = val.to_string(),
                        "useragent" => def.user_agent = val.to_string(),
                        _ => {}
                    }
                    continue;
                }
            }
        }

        match active {
            ActiveScript::Index => index_lines.push(line.to_string()),
            ActiveScript::Album => album_lines.push(line.to_string()),
            ActiveScript::None => {}
        }
    }

    def.parser_script_index = index_lines.join("\n");
    def.parser_script_album = album_lines.join("\n");

    if def.name.trim().is_empty() {
        return Err("Mp3tag .src source is missing a [Name] key.".to_string());
    }
    if def.index_url.trim().is_empty() && def.album_url.trim().is_empty() {
        return Err(format!(
            "Mp3tag .src source '{}' defines neither [IndexUrl] nor [AlbumUrl].",
            def.name
        ));
    }
    Ok(def)
}

pub fn build_mp3tag_src_search_url(def: &Mp3tagSrcDef, artist: &str, album: &str) -> String {
    let raw_query = format!("{} {}", artist.trim(), album.trim())
        .trim()
        .to_string();
    let encoded = encode_src_param(&raw_query, &def.word_separator, &def.encoding);
    let enc_artist = encode_src_param(artist.trim(), &def.word_separator, &def.encoding);
    let enc_album = encode_src_param(album.trim(), &def.word_separator, &def.encoding);
    def.index_url
        .replace("%s", &encoded)
        .replace("%artist%", &enc_artist)
        .replace("%album%", &enc_album)
}

pub fn build_mp3tag_src_album_url(def: &Mp3tagSrcDef, id_or_url: &str) -> String {
    let trimmed = id_or_url.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_string();
    }
    if def.album_url.contains("%s") {
        def.album_url.replace("%s", trimmed)
    } else if def.album_url.trim().is_empty() {
        trimmed.to_string()
    } else {
        format!("{}{}", def.album_url.trim(), trimmed)
    }
}

fn encode_src_param(input: &str, word_sep: &str, encoding: &str) -> String {
    let sep = if word_sep.is_empty() { "+" } else { word_sep };
    let words: Vec<String> = input
        .split_whitespace()
        .map(|w| {
            if encoding == "iso-8859-1" {
                w.bytes()
                    .map(|b| match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                            (b as char).to_string()
                        }
                        other => format!("%{other:02X}"),
                    })
                    .collect()
            } else {
                encode_query_component(w)
            }
        })
        .collect();
    words.join(sep)
}

#[derive(Debug, Clone)]
struct ScriptStmt {
    cmd: String,
    args: Vec<String>,
}

fn parse_script_line(line: &str) -> Option<ScriptStmt> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let mut tokens = Vec::new();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        if chars[i] == '#' {
            break;
        }
        if chars[i] == '"' {
            i += 1;
            let mut buf = String::new();
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() && matches!(chars[i + 1], '"' | '\\') {
                    buf.push(chars[i + 1]);
                    i += 2;
                } else if chars[i] == '"' {
                    i += 1;
                    break;
                } else {
                    buf.push(chars[i]);
                    i += 1;
                }
            }
            tokens.push(buf);
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
            tokens.push(chars[start..i].iter().collect());
        }
    }
    let cmd = tokens.first()?.to_ascii_lowercase();
    let args = tokens.into_iter().skip(1).collect();
    Some(ScriptStmt { cmd, args })
}

struct JsonIterFrame {
    items: Vec<Value>,
    index: usize,
    loop_start_pc: usize,
    saved_current: Option<Value>,
}

struct ScriptVm {
    lines: Vec<String>,
    line_idx: usize,
    char_idx: usize,
    current_output: String,
    outputs: HashMap<String, String>,
    vars: HashMap<String, String>,
    json_mode: bool,
    json_root: Option<Value>,
    json_current: Option<Value>,
    json_obj_stack: Vec<Option<Value>>,
    json_loop_stack: Vec<JsonIterFrame>,
    do_stack: Vec<usize>,
}

impl ScriptVm {
    fn new(input: &str) -> Self {
        let lines: Vec<String> = input.lines().map(|l| l.to_string()).collect();
        let json_root = serde_json::from_str::<Value>(input).ok();
        let json_current = json_root.clone();
        Self {
            lines,
            line_idx: 0,
            char_idx: 0,
            current_output: "OUTPUT".to_string(),
            outputs: HashMap::new(),
            vars: HashMap::new(),
            json_mode: false,
            json_root,
            json_current,
            json_obj_stack: Vec::new(),
            json_loop_stack: Vec::new(),
            do_stack: Vec::new(),
        }
    }

    fn current_line(&self) -> &str {
        self.lines
            .get(self.line_idx)
            .map(String::as_str)
            .unwrap_or("")
    }

    fn current_slice(&self) -> &str {
        let line = self.current_line();
        if self.char_idx >= line.len() {
            ""
        } else {
            &line[self.char_idx..]
        }
    }

    fn append_output(&mut self, text: &str) {
        self.outputs
            .entry(self.current_output.clone())
            .or_default()
            .push_str(text);
    }

    fn find_line(&mut self, needle: &str, skip_count: usize) -> bool {
        let mut idx = self.line_idx;
        let mut skipped = 0usize;
        while idx < self.lines.len() {
            if self.lines[idx].contains(needle) {
                if skipped >= skip_count {
                    self.line_idx = idx;
                    self.char_idx = 0;
                    return true;
                }
                skipped += 1;
            }
            idx += 1;
        }
        false
    }

    fn find_in_line(&mut self, needle: &str, skip_count: usize) -> bool {
        let line = self.current_line();
        let mut pos = self.char_idx.min(line.len());
        let mut skipped = 0usize;
        while let Some(rel) = line[pos..].find(needle) {
            let match_end = pos + rel + needle.len();
            if skipped >= skip_count {
                self.char_idx = match_end;
                return true;
            }
            skipped += 1;
            pos = match_end;
        }
        false
    }

    fn json_lookup(&self, key: &str) -> Option<&Value> {
        let k = key.trim();
        let cur = self.json_current.as_ref().or(self.json_root.as_ref())?;
        if k.is_empty() {
            return Some(cur);
        }
        json_get_value(cur, k).or_else(|| self.json_root.as_ref().and_then(|r| json_get_value(r, k)))
    }
}

fn value_to_scalar_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => if *b { "1" } else { "0" }.to_string(),
        _ => String::new(),
    }
}

fn find_matching_else_or_endif(stmts: &[ScriptStmt], if_pc: usize) -> (Option<usize>, usize) {
    let mut depth = 1usize;
    let mut else_pc = None;
    let mut pc = if_pc + 1;
    while pc < stmts.len() {
        match stmts[pc].cmd.as_str() {
            "if" | "ifnot" | "ifoutput" | "ifvar" | "ifgreater" | "iflonger" => depth += 1,
            "else" if depth == 1 && else_pc.is_none() => else_pc = Some(pc),
            "endif" => {
                depth -= 1;
                if depth == 0 {
                    return (else_pc, pc);
                }
            }
            _ => {}
        }
        pc += 1;
    }
    (else_pc, stmts.len())
}

fn find_matching_foreach_end(stmts: &[ScriptStmt], start_pc: usize) -> usize {
    let mut depth = 1usize;
    let mut pc = start_pc + 1;
    while pc < stmts.len() {
        match stmts[pc].cmd.as_str() {
            "json_foreach" | "json_foreach_reverse" => depth += 1,
            "json_foreach_end" => {
                depth -= 1;
                if depth == 0 {
                    return pc;
                }
            }
            _ => {}
        }
        pc += 1;
    }
    stmts.len()
}

fn execute_src_script(script: &str, body: &str) -> Result<HashMap<String, String>, String> {
    let stmts: Vec<ScriptStmt> = script.lines().filter_map(parse_script_line).collect();
    let mut vm = ScriptVm::new(body);
    let mut do_iters: HashMap<usize, usize> = HashMap::new();
    let mut pc = 0usize;
    let mut total_steps = 0usize;
    const MAX_STEPS: usize = 200_000;

    while pc < stmts.len() {
        total_steps += 1;
        if total_steps > MAX_STEPS {
            return Err("Web Source script exceeded execution step limit.".to_string());
        }
        let stmt = &stmts[pc];
        match stmt.cmd.as_str() {
            "outputto" => {
                if let Some(target) = stmt.args.first() {
                    vm.current_output = target.trim().to_ascii_uppercase();
                }
            }
            "set" => {
                if let Some(target) = stmt.args.first() {
                    let key = target.trim().to_ascii_uppercase();
                    let val = stmt.args.get(1).cloned().unwrap_or_default();
                    vm.outputs.insert(key, val);
                }
            }
            "gotoline" => {
                if let Some(n) = stmt.args.first().and_then(|s| s.parse::<usize>().ok()) {
                    vm.line_idx = n.saturating_sub(1).min(vm.lines.len().saturating_sub(1));
                    vm.char_idx = 0;
                }
            }
            "moveline" => {
                let delta = stmt
                    .args
                    .first()
                    .and_then(|s| s.parse::<isize>().ok())
                    .unwrap_or(0);
                let next = (vm.line_idx as isize + delta)
                    .clamp(0, vm.lines.len().saturating_sub(1) as isize) as usize;
                vm.line_idx = next;
                vm.char_idx = 0;
            }
            "movechar" => {
                let delta = stmt
                    .args
                    .first()
                    .and_then(|s| s.parse::<isize>().ok())
                    .unwrap_or(0);
                let line = vm.current_line();
                if delta >= 0 {
                    vm.char_idx = (vm.char_idx + delta as usize).min(line.len());
                } else {
                    vm.char_idx = vm.char_idx.saturating_sub((-delta) as usize);
                }
            }
            "findline" => {
                let needle = stmt.args.first().map(String::as_str).unwrap_or("");
                let skip = stmt
                    .args
                    .get(1)
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                let _ = vm.find_line(needle, skip);
            }
            "findinline" => {
                let needle = stmt.args.first().map(String::as_str).unwrap_or("");
                let skip = stmt
                    .args
                    .get(1)
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                let _ = vm.find_in_line(needle, skip);
            }
            "say" => {
                if let Some(txt) = stmt.args.first() {
                    vm.append_output(txt);
                }
            }
            "saynewline" => vm.append_output("\n"),
            "sayoutput" => {
                if let Some(k) = stmt.args.first() {
                    let val = vm
                        .outputs
                        .get(&k.trim().to_ascii_uppercase())
                        .cloned()
                        .unwrap_or_default();
                    vm.append_output(&val);
                }
            }
            "sayrest" => {
                let rest = vm.current_slice().to_string();
                vm.char_idx = vm.current_line().len();
                vm.append_output(&rest);
            }
            "sayuntilnl" => {
                let rest = vm.current_slice().to_string();
                vm.char_idx = vm.current_line().len();
                vm.append_output(&rest);
            }
            "sayuntil" => {
                let delim = stmt.args.first().map(String::as_str).unwrap_or("");
                let slice = vm.current_slice();
                if delim.is_empty() {
                    let text = slice.to_string();
                    vm.char_idx = vm.current_line().len();
                    vm.append_output(&text);
                } else if let Some(pos) = slice.find(delim) {
                    let text = slice[..pos].to_string();
                    vm.char_idx += pos;
                    vm.append_output(&text);
                } else {
                    let text = slice.to_string();
                    vm.char_idx = vm.current_line().len();
                    vm.append_output(&text);
                }
            }
            "saynchars" => {
                let n = stmt
                    .args
                    .first()
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);
                let taken: String = vm.current_slice().chars().take(n).collect();
                vm.char_idx = (vm.char_idx + taken.len()).min(vm.current_line().len());
                vm.append_output(&taken);
            }
            "saynextnumber" => {
                let slice = vm.current_slice();
                let mut byte_pos = 0usize;
                let mut started = false;
                let mut num = String::new();
                for (off, ch) in slice.char_indices() {
                    if ch.is_ascii_digit() {
                        started = true;
                        num.push(ch);
                        byte_pos = off + ch.len_utf8();
                    } else if started {
                        break;
                    }
                }
                if started {
                    vm.char_idx += byte_pos;
                    vm.append_output(&num);
                }
            }
            "sayregexp" => {
                if let Some(pat) = stmt.args.first() {
                    let repl = stmt.args.get(1).map(String::as_str);
                    if let Ok(re) = Regex::new(pat) {
                        let slice = vm.current_slice().to_string();
                        if let Some(m) = re.find(&slice) {
                            let matched = match repl {
                                Some(r) => re.replace(m.as_str(), r).into_owned(),
                                None => m.as_str().to_string(),
                            };
                            vm.char_idx += m.end();
                            vm.append_output(&matched);
                        }
                    }
                }
            }
            "replace" => {
                if let (Some(from), Some(to)) = (stmt.args.first(), stmt.args.get(1))
                    && let Some(line) = vm.lines.get_mut(vm.line_idx)
                {
                    *line = line.replace(from, to);
                    vm.char_idx = vm.char_idx.min(line.len());
                }
            }
            "regexpreplace" => {
                if let (Some(pat), Some(to)) = (stmt.args.first(), stmt.args.get(1))
                    && let Ok(re) = RegexBuilder::new(pat).case_insensitive(false).build()
                    && let Some(line) = vm.lines.get_mut(vm.line_idx)
                {
                    *line = re.replace_all(line, to.as_str()).into_owned();
                    vm.char_idx = vm.char_idx.min(line.len());
                }
            }
            "unspace" => {
                if let Some(line) = vm.lines.get_mut(vm.line_idx) {
                    *line = line.trim().to_string();
                    vm.char_idx = vm.char_idx.min(line.len());
                }
            }
            "killtag" => {
                let repl = stmt.args.get(1).map(String::as_str).unwrap_or("");
                if let Ok(re) = Regex::new(r"<[^>]+>")
                    && let Some(line) = vm.lines.get_mut(vm.line_idx)
                {
                    *line = re.replace_all(line, repl).into_owned();
                    vm.char_idx = vm.char_idx.min(line.len());
                }
            }
            "joinlines" => {
                let n = stmt
                    .args
                    .first()
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1);
                for _ in 0..n {
                    if vm.line_idx + 1 < vm.lines.len() {
                        let next = vm.lines.remove(vm.line_idx + 1);
                        vm.lines[vm.line_idx].push(' ');
                        vm.lines[vm.line_idx].push_str(next.trim_start());
                    }
                }
            }
            "joinuntil" => {
                let delim = stmt.args.first().map(String::as_str).unwrap_or("");
                while !delim.is_empty()
                    && !vm.current_line().contains(delim)
                    && vm.line_idx + 1 < vm.lines.len()
                {
                    let next = vm.lines.remove(vm.line_idx + 1);
                    vm.lines[vm.line_idx].push(' ');
                    vm.lines[vm.line_idx].push_str(next.trim_start());
                }
            }
            "json" => {
                vm.json_mode = stmt
                    .args
                    .first()
                    .is_some_and(|s| s.eq_ignore_ascii_case("on"));
                if vm.json_mode && vm.json_root.is_none() {
                    vm.json_root = serde_json::from_str::<Value>(body).ok();
                    vm.json_current = vm.json_root.clone();
                }
            }
            "json_select" => {
                if let Some(key) = stmt.args.first()
                    && let Some(val) = vm.json_lookup(key)
                {
                    let txt = value_to_scalar_string(val);
                    if !txt.is_empty() {
                        vm.append_output(&txt);
                    }
                }
            }
            "json_select_object" => {
                let key = stmt.args.first().map(String::as_str).unwrap_or("");
                let next_obj = vm.json_lookup(key).cloned();
                vm.json_obj_stack.push(vm.json_current.clone());
                if next_obj.is_some() {
                    vm.json_current = next_obj;
                }
            }
            "json_unselect_object" => {
                if let Some(prev) = vm.json_obj_stack.pop() {
                    vm.json_current = prev;
                }
            }
            "json_select_array" => {
                if let (Some(key), Some(idx_str)) = (stmt.args.first(), stmt.args.get(1))
                    && let Ok(idx) = idx_str.parse::<usize>()
                    && let Some(Value::Array(arr)) = vm.json_lookup(key)
                    && let Some(item) = arr.get(idx)
                {
                    let txt = value_to_scalar_string(item);
                    if !txt.is_empty() {
                        vm.append_output(&txt);
                    }
                }
            }
            "json_select_many" => {
                if let (Some(arr_key), Some(field_key), Some(sep)) =
                    (stmt.args.first(), stmt.args.get(1), stmt.args.get(2))
                    && let Some(Value::Array(arr)) = vm.json_lookup(arr_key)
                {
                    let parts: Vec<String> = arr
                        .iter()
                        .filter_map(|item| {
                            if field_key.is_empty() {
                                let s = value_to_scalar_string(item);
                                (!s.is_empty()).then_some(s)
                            } else {
                                json_get_value(item, field_key)
                                    .map(value_to_scalar_string)
                                    .filter(|s| !s.is_empty())
                            }
                        })
                        .collect();
                    vm.append_output(&parts.join(sep));
                }
            }
            "json_foreach" | "json_foreach_reverse" => {
                let rev = stmt.cmd == "json_foreach_reverse";
                let key = stmt.args.first().map(String::as_str).unwrap_or("");
                let mut items = match vm.json_lookup(key) {
                    Some(Value::Array(arr)) => arr.clone(),
                    _ => Vec::new(),
                };
                if rev {
                    items.reverse();
                }
                if items.is_empty() {
                    pc = find_matching_foreach_end(&stmts, pc);
                } else {
                    let saved = vm.json_current.clone();
                    vm.json_current = Some(items[0].clone());
                    vm.json_loop_stack.push(JsonIterFrame {
                        items,
                        index: 0,
                        loop_start_pc: pc,
                        saved_current: saved,
                    });
                }
            }
            "json_foreach_end" => {
                if let Some(mut top) = vm.json_loop_stack.pop() {
                    top.index += 1;
                    if top.index < top.items.len() {
                        vm.json_current = Some(top.items[top.index].clone());
                        pc = top.loop_start_pc + 1;
                        vm.json_loop_stack.push(top);
                        continue;
                    } else {
                        vm.json_current = top.saved_current;
                    }
                }
            }
            "do" => {
                vm.do_stack.push(pc);
                do_iters.entry(pc).or_insert(0);
            }
            "while" => {
                let needle = stmt.args.first().map(String::as_str).unwrap_or("");
                let max_cnt = stmt
                    .args
                    .get(1)
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(500);
                if let Some(&start_pc) = vm.do_stack.last() {
                    let count = do_iters.entry(start_pc).or_insert(0);
                    *count += 1;
                    let cond = !needle.is_empty() && vm.current_slice().contains(needle);
                    if cond && *count < max_cnt {
                        pc = start_pc + 1;
                        continue;
                    }
                    vm.do_stack.pop();
                    do_iters.remove(&start_pc);
                }
            }
            "if" | "ifnot" | "ifoutput" | "ifvar" => {
                let cond = match stmt.cmd.as_str() {
                    "if" => stmt
                        .args
                        .first()
                        .is_some_and(|s| vm.current_slice().contains(s.as_str())),
                    "ifnot" => !stmt
                        .args
                        .first()
                        .is_some_and(|s| vm.current_slice().contains(s.as_str())),
                    "ifoutput" => stmt.args.first().is_some_and(|s| {
                        !vm.outputs
                            .get(&s.trim().to_ascii_uppercase())
                            .map(|v| v.trim().is_empty())
                            .unwrap_or(true)
                    }),
                    "ifvar" => {
                        let k = stmt.args.first().map(String::as_str).unwrap_or("");
                        let expected = stmt.args.get(1).map(String::as_str).unwrap_or("");
                        vm.vars.get(k).map(String::as_str) == Some(expected)
                    }
                    _ => false,
                };
                if !cond {
                    let (else_pc, end_pc) = find_matching_else_or_endif(&stmts, pc);
                    pc = else_pc.map(|e| e + 1).unwrap_or(end_pc + 1);
                    continue;
                }
            }
            "else" => {
                // We executed the truthy branch; skip until matching EndIf.
                let (_, end_pc) = find_matching_else_or_endif(&stmts, pc.saturating_sub(1));
                let mut depth = 1usize;
                let mut scan = pc + 1;
                while scan < stmts.len() {
                    match stmts[scan].cmd.as_str() {
                        "if" | "ifnot" | "ifoutput" | "ifvar" => depth += 1,
                        "endif" => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    scan += 1;
                }
                let _ = end_pc;
                pc = scan + 1;
                continue;
            }
            "endif" => {}
            other => {
                tracing::debug!(cmd = other, "Ignoring unsupported Mp3tag .src command");
            }
        }
        pc += 1;
    }

    Ok(vm.outputs)
}

pub fn parse_mp3tag_src_index(
    def: &Mp3tagSrcDef,
    body: &str,
) -> Result<Vec<MbReleaseSummary>, String> {
    let outputs = execute_src_script(&def.parser_script_index, body)?;
    if let Some(raw_out) = outputs.get("OUTPUT")
        && !raw_out.trim().is_empty()
        && !def.index_format.trim().is_empty()
    {
        let cols: Vec<String> = def
            .index_format
            .split('|')
            .map(|c| c.trim().trim_matches('%').to_ascii_lowercase())
            .collect();
        let mut results = Vec::new();
        for (idx, line) in raw_out.lines().enumerate() {
            let line_t = line.trim();
            if line_t.is_empty() {
                continue;
            }
            let cells: Vec<&str> = line_t.split('|').collect();
            let mut rel = MbReleaseSummary {
                score: (100usize.saturating_sub(idx * 2)) as u32,
                ..Default::default()
            };
            for (c_idx, col_name) in cols.iter().enumerate() {
                let val = cells.get(c_idx).copied().unwrap_or("").trim().to_string();
                match col_name.as_str() {
                    "_url" | "url" => rel.id = val,
                    "_preview" => rel.preview_url = val,
                    "album" | "title" => rel.title = val,
                    "artist" => rel.artist = val,
                    "year" | "date" => rel.date = val,
                    "country" => rel.country = val,
                    "publisher" | "label" => rel.label = val,
                    "tracks" => rel.track_count = val.parse().unwrap_or(0),
                    _ => {}
                }
            }
            if !rel.id.is_empty() || !rel.title.is_empty() {
                results.push(rel);
            }
        }
        if !results.is_empty() {
            return Ok(results);
        }
    }

    let split_pipe = |k: &str| -> Vec<String> {
        outputs
            .get(k)
            .map(|s| {
                s.split('|')
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    let urls = split_pipe("_URL");
    let albums = split_pipe("ALBUM");
    let artists = split_pipe("ARTIST");
    let years = split_pipe("YEAR");
    let count = urls.len().max(albums.len());
    let mut results = Vec::new();
    for i in 0..count {
        let id = urls.get(i).cloned().unwrap_or_default();
        let title = albums.get(i).cloned().unwrap_or_default();
        if id.is_empty() && title.is_empty() {
            continue;
        }
        results.push(MbReleaseSummary {
            id,
            title,
            artist: artists.get(i).cloned().unwrap_or_default(),
            date: years.get(i).cloned().unwrap_or_default(),
            score: (100usize.saturating_sub(i * 2)) as u32,
            ..Default::default()
        });
    }
    Ok(results)
}

pub fn parse_mp3tag_src_album(
    def: &Mp3tagSrcDef,
    fallback_id: &str,
    body: &str,
) -> Result<(MbReleaseDetail, Option<String>), String> {
    let outputs = execute_src_script(&def.parser_script_album, body)?;
    let get = |key: &str| -> String { outputs.get(key).map(|s| s.trim().to_string()).unwrap_or_default() };

    let title = get("ALBUM");
    let artist = {
        let a = get("ALBUMARTIST");
        if a.is_empty() { get("ARTIST") } else { a }
    };
    let year_raw = get("YEAR");
    let year: String = year_raw.chars().take(4).collect();
    let cover_url = {
        let c = get("COVERURL");
        (!c.is_empty()).then_some(c)
    };

    let track_titles: Vec<String> = get("TRACKS")
        .split('|')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let lengths: Vec<String> = get("_LENGTH")
        .split('|')
        .map(|s| s.trim().to_string())
        .collect();
    let tr_artists: Vec<String> = get("ARTIST")
        .split('|')
        .map(|s| s.trim().to_string())
        .collect();
    let total_in_disc = track_titles.len();
    let mut tracks = Vec::with_capacity(total_in_disc);
    for (idx, tr_title) in track_titles.into_iter().enumerate() {
        let len_ms = lengths.get(idx).and_then(|s| parse_src_duration_ms(s));
        let tr_artist = if tr_artists.len() == total_in_disc {
            tr_artists[idx].clone()
        } else {
            artist.clone()
        };
        tracks.push(MbTrackEntry {
            disc: 1,
            position: (idx + 1) as u32,
            total_in_disc,
            title: tr_title,
            artist: tr_artist,
            length_ms: len_ms,
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        });
    }

    let mut credits = Vec::new();
    for (k, v) in &outputs {
        let trimmed = v.trim();
        if trimmed.is_empty()
            || matches!(
                k.as_str(),
                "OUTPUT"
                    | "_URL"
                    | "ALBUM"
                    | "ARTIST"
                    | "ALBUMARTIST"
                    | "YEAR"
                    | "GENRE"
                    | "PUBLISHER"
                    | "LABEL"
                    | "COUNTRY"
                    | "BARCODE"
                    | "CATALOG"
                    | "COVERURL"
                    | "TRACKS"
                    | "_LENGTH"
            )
        {
            continue;
        }
        credits.push((k.clone(), trimmed.to_string()));
    }

    Ok((
        MbReleaseDetail {
            id: fallback_id.to_string(),
            title,
            artist,
            year,
            release_date: year_raw,
            genre: get("GENRE"),
            label: {
                let p = get("PUBLISHER");
                if p.is_empty() { get("LABEL") } else { p }
            },
            catalog_no: get("CATALOG"),
            country: get("COUNTRY"),
            barcode: get("BARCODE"),
            tracks,
            disc_total: 1,
            credits,
            ..Default::default()
        },
        cover_url,
    ))
}

fn parse_src_duration_ms(raw: &str) -> Option<u64> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Some((m, s)) = t.split_once(':') {
        let mins = m.trim().parse::<u64>().ok()?;
        let secs = s.trim().parse::<u64>().ok()?;
        return Some((mins * 60 + secs) * 1000);
    }
    t.parse::<u64>().ok().map(|n| if n > 1000 { n } else { n * 1000 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mp3tag_src_parses_and_executes_html_and_json_scripts() {
        let src_text = r#"
[Name]=DemoWebSource
[BasedOn]=https://example.org
[IndexUrl]=https://example.org/search?q=%s
[AlbumUrl]=https://example.org/album/
[WordSeparator]=+
[IndexFormat]=%_url%|%album%|%artist%|%year%
[ParserScriptIndex]=...
json "ON"
OutputTo "OUTPUT"
json_foreach "results"
  json_select "id"
  say "|"
  json_select "title"
  say "|"
  json_select "artist"
  say "|"
  json_select "year"
  saynewline
json_foreach_end

[ParserScriptAlbum]=...
findline "<h1>"
findinline "<h1>"
OutputTo "ALBUM"
sayuntil "</h1>"
findline "<div class=\"track\">"
do
  findinline "<div class=\"track\">"
  OutputTo "TRACKS"
  sayuntil "</div>"
  say "|"
  moveline 1
while "<div class=\"track\">"
"#;
        let def = parse_mp3tag_src(src_text, "Fallback").unwrap();
        assert_eq!(def.name, "DemoWebSource");
        let url = build_mp3tag_src_search_url(&def, "Daft Punk", "Discovery");
        assert_eq!(url, "https://example.org/search?q=Daft+Punk+Discovery");

        let idx_json = r#"{"results":[{"id":"42","title":"Discovery","artist":"Daft Punk","year":"2001"}]}"#;
        let list = parse_mp3tag_src_index(&def, idx_json).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "42");
        assert_eq!(list[0].title, "Discovery");
        assert_eq!(list[0].artist, "Daft Punk");
        assert_eq!(list[0].date, "2001");

        let album_html = "<html>\n<h1>Discovery</h1>\n<div class=\"track\">One More Time</div>\n<div class=\"track\">Aerodynamic</div>\n</html>";
        let (det, _) = parse_mp3tag_src_album(&def, "42", album_html).unwrap();
        assert_eq!(det.title, "Discovery");
        assert_eq!(det.tracks.len(), 2);
        assert_eq!(det.tracks[0].title, "One More Time");
        assert_eq!(det.tracks[1].title, "Aerodynamic");
    }
}
