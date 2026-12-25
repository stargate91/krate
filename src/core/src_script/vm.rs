use std::collections::HashMap;
use std::path::{Path, PathBuf};

use regex::RegexBuilder;
use serde_json::Value;

use crate::core::online_types::encode_query_component;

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

fn json_val_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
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

struct JumpTable {
    if_to_else: HashMap<usize, usize>,
    if_to_end: HashMap<usize, usize>,
    else_to_end: HashMap<usize, usize>,
    while_to_do: HashMap<usize, usize>,
}

impl JumpTable {
    fn build(cmds: &[String]) -> Self {
        let mut if_to_else = HashMap::new();
        let mut if_to_end = HashMap::new();
        let mut else_to_end = HashMap::new();
        let mut do_stack: Vec<usize> = Vec::new();
        let mut if_stack: Vec<(usize, Option<usize>)> = Vec::new();
        let mut while_to_do = HashMap::new();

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

        Self {
            if_to_else,
            if_to_end,
            else_to_end,
            while_to_do,
        }
    }
}

struct SrcVm {
    lines: Vec<String>,
    cur_line: usize,
    cur_col: usize,
    current_output: String,
    outputs: HashMap<String, String>,
    json_mode: bool,
    json_root: Option<Value>,
    json_stack: Vec<JsonScope>,
    debug_log_path: Option<PathBuf>,
}

impl SrcVm {
    fn new(input: &str) -> Self {
        Self {
            lines: input.lines().map(|l| l.to_string()).collect(),
            cur_line: 0,
            cur_col: 0,
            current_output: "output".to_string(),
            outputs: HashMap::new(),
            json_mode: false,
            json_root: serde_json::from_str(input).ok(),
            json_stack: Vec::new(),
            debug_log_path: None,
        }
    }

    fn current_slice(&self) -> String {
        if let Some(line) = self.lines.get(self.cur_line) {
            let safe = self.cur_col.min(line.len());
            line[safe..].to_string()
        } else {
            String::new()
        }
    }

    fn append_output(&mut self, text: &str) {
        self.outputs
            .entry(self.current_output.clone())
            .or_default()
            .push_str(text);
    }

    fn active_json_node(&self) -> Option<&Value> {
        if let Some(top) = self.json_stack.last() {
            match top {
                JsonScope::Array { items, idx, .. } => items.get(*idx),
                JsonScope::Object { value } => Some(value),
            }
        } else {
            self.json_root.as_ref()
        }
    }

    fn eval_condition(&self, op: &str, arg1: &str) -> bool {
        let s = self.current_slice();
        match op {
            "if" => s.contains(arg1),
            "ifnot" => !s.contains(arg1),
            "ifequal" => s.trim() == arg1,
            "iflonger" => {
                let n = arg1.parse::<usize>().unwrap_or(0);
                s.chars().count() > n
            }
            "ifgreater" => {
                let n = arg1.parse::<i64>().unwrap_or(0);
                parse_leading_int(&s) > n
            }
            "ifless" => {
                let n = arg1.parse::<i64>().unwrap_or(0);
                parse_leading_int(&s) < n
            }
            _ => false,
        }
    }
}

fn parse_leading_int(s: &str) -> i64 {
    s.split(|c: char| !c.is_ascii_digit() && c != '-')
        .find(|p| !p.is_empty())
        .and_then(|p| p.parse::<i64>().ok())
        .unwrap_or(0)
}

pub fn execute_src_script_with_options(
    script: &str,
    input: &str,
    debug_dir: Option<&Path>,
    settings_overrides: &HashMap<String, String>,
) -> HashMap<String, String> {
    let expanded_script = apply_src_settings_placeholders(script, settings_overrides);
    let cmds: Vec<String> = expanded_script
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    let jumps = JumpTable::build(&cmds);
    let mut vm = SrcVm::new(input);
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

        if let Some(ref log_p) = vm.debug_log_path {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(log_p) {
                let _ = writeln!(f, "[{pc}] L{}:C{} {}", vm.cur_line + 1, vm.cur_col, cmds[pc]);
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
                    vm.debug_log_path = Some(dir.join(fname));
                } else {
                    vm.debug_log_path = None;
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
                    vm.current_output = arg1.to_ascii_uppercase();
                }
            }
            "set" => {
                if !arg1.is_empty() {
                    let key = arg1.to_ascii_uppercase();
                    if arg2.is_empty() {
                        vm.outputs.remove(&key);
                    } else {
                        vm.outputs.insert(key, arg2.to_string());
                    }
                }
            }
            "appendoutput" | "sayoutput" => {
                let val = vm
                    .outputs
                    .get(&arg1.to_ascii_uppercase())
                    .cloned()
                    .unwrap_or_default();
                vm.append_output(&val);
            }
            "say" => vm.append_output(arg1),
            "saynewline" => vm.append_output("\n"),
            "sayrest" | "sayuntilnl" => {
                let s = vm.current_slice();
                vm.append_output(&s);
                vm.cur_col = vm.lines.get(vm.cur_line).map(|l| l.len()).unwrap_or(0);
            }
            "sayuntil" => {
                let s = vm.current_slice();
                if let Some(pos) = s.find(arg1) {
                    vm.append_output(&s[..pos]);
                    vm.cur_col += pos + arg1.len();
                } else {
                    vm.append_output(&s);
                    vm.cur_col = vm.lines.get(vm.cur_line).map(|l| l.len()).unwrap_or(0);
                }
            }
            "sayuntilml" => {
                let mut acc = String::new();
                while vm.cur_line < vm.lines.len() {
                    let s = vm.current_slice();
                    if let Some(pos) = s.find(arg1) {
                        acc.push_str(&s[..pos]);
                        vm.cur_col += pos + arg1.len();
                        break;
                    } else {
                        acc.push_str(&s);
                        acc.push('\n');
                        vm.cur_line += 1;
                        vm.cur_col = 0;
                    }
                }
                vm.append_output(&acc);
            }
            "saynext" => {
                let s = vm.current_slice();
                let delims = if arg1.is_empty() { " \t<\"" } else { arg1 };
                let end_pos = s
                    .char_indices()
                    .find(|&(_, ch)| delims.contains(ch))
                    .map(|(i, _)| i)
                    .unwrap_or(s.len());
                vm.append_output(&s[..end_pos]);
                vm.cur_col += end_pos;
            }
            "saynchars" => {
                let n: usize = arg1.parse().unwrap_or(0);
                let s = vm.current_slice();
                let taken: String = s.chars().take(n).collect();
                vm.cur_col += taken.len();
                vm.append_output(&taken);
            }
            "sayregexp" => {
                let s = vm.current_slice();
                if let Ok(re) = RegexBuilder::new(arg1).build()
                    && let Some(m) = re.find(&s)
                {
                    let out = if arg2.is_empty() {
                        m.as_str().to_string()
                    } else {
                        re.replace(m.as_str(), arg2).into_owned()
                    };
                    vm.append_output(&out);
                    vm.cur_col += m.end();
                }
            }
            "findline" => {
                let start = vm.cur_line;
                if let Some(found) = (start..vm.lines.len()).find(|&i| vm.lines[i].contains(arg1)) {
                    vm.cur_line = found;
                    vm.cur_col = 0;
                } else {
                    vm.cur_line = vm.lines.len();
                    vm.cur_col = 0;
                }
            }
            "findinline" => {
                let s = vm.current_slice();
                if let Some(pos) = s.find(arg1) {
                    vm.cur_col += pos + arg1.len();
                }
            }
            "findinlineml" => {
                while vm.cur_line < vm.lines.len() {
                    let s = vm.current_slice();
                    if let Some(pos) = s.find(arg1) {
                        vm.cur_col += pos + arg1.len();
                        break;
                    }
                    vm.cur_line += 1;
                    vm.cur_col = 0;
                }
            }
            "joinuntil" => {
                if vm.cur_line < vm.lines.len() {
                    let mut end = vm.cur_line;
                    while end + 1 < vm.lines.len() && !vm.lines[end].contains(arg1) {
                        end += 1;
                    }
                    if end > vm.cur_line {
                        let merged = vm.lines[vm.cur_line..=end].join(" ");
                        vm.lines.splice(vm.cur_line..=end, std::iter::once(merged));
                    }
                }
            }
            "joinlines" => {
                let count: usize = arg1.parse().unwrap_or(1).max(1);
                if vm.cur_line < vm.lines.len() {
                    let end = (vm.cur_line + count - 1).min(vm.lines.len() - 1);
                    if end > vm.cur_line {
                        let merged = vm.lines[vm.cur_line..=end].join(" ");
                        vm.lines.splice(vm.cur_line..=end, std::iter::once(merged));
                    }
                }
            }
            "moveline" => {
                let delta: isize = arg1.parse().unwrap_or(0);
                vm.cur_line =
                    (vm.cur_line as isize + delta).clamp(0, vm.lines.len() as isize) as usize;
                vm.cur_col = 0;
            }
            "movechar" | "skipchars" => {
                let delta: isize = arg1.parse().unwrap_or(0);
                let line_len = vm.lines.get(vm.cur_line).map(|l| l.len()).unwrap_or(0);
                vm.cur_col = (vm.cur_col as isize + delta).clamp(0, line_len as isize) as usize;
            }
            "gotoline" => {
                let target: usize = arg1.parse::<usize>().unwrap_or(1).saturating_sub(1);
                vm.cur_line = target.min(vm.lines.len());
                vm.cur_col = 0;
            }
            "unspace" => {
                if let Some(line) = vm.lines.get(vm.cur_line) {
                    let s = &line[vm.cur_col.min(line.len())..];
                    let ws = s.len() - s.trim_start().len();
                    vm.cur_col += ws;
                }
            }
            "urlencode" => {
                if let Some(val) = vm.outputs.get_mut(&vm.current_output) {
                    *val = encode_query_component(val);
                }
            }
            "urldecode" => {
                if let Some(val) = vm.outputs.get_mut(&vm.current_output) {
                    *val = url_decode_str(val);
                }
            }
            "unescape" => {
                if let Some(val) = vm.outputs.get_mut(&vm.current_output) {
                    *val = decode_html_entities(val);
                }
            }
            "html2txt" => {
                if let Some(val) = vm.outputs.get_mut(&vm.current_output) {
                    let stripped = if let Some(ref re) = html_tag_re {
                        re.replace_all(val, "").into_owned()
                    } else {
                        val.clone()
                    };
                    *val = decode_html_entities(&stripped);
                }
            }
            "killtag" => {
                if let Some(val) = vm.outputs.get_mut(&vm.current_output) {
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
                if let Some(val) = vm.outputs.get_mut(&vm.current_output) {
                    *val = val.replace(arg1, arg2);
                }
            }
            "regexpreplace" => {
                if let Some(val) = vm.outputs.get_mut(&vm.current_output)
                    && let Ok(re) = RegexBuilder::new(arg1).build()
                {
                    *val = re.replace_all(val, arg2).into_owned();
                }
            }
            "json" => vm.json_mode = arg1.eq_ignore_ascii_case("on"),
            "json_select" => {
                if vm.json_mode
                    && let Some(val_str) = vm
                        .active_json_node()
                        .and_then(|n| n.get(arg1))
                        .map(json_val_to_string)
                {
                    vm.append_output(&val_str);
                }
            }
            "json_select_array" => {
                if vm.json_mode {
                    let idx_1: usize = arg2.parse().unwrap_or(1).max(1);
                    if let Some(val_str) = vm
                        .active_json_node()
                        .and_then(|n| n.get(arg1))
                        .and_then(|v| v.as_array())
                        .and_then(|arr| arr.get(idx_1 - 1))
                        .map(json_val_to_string)
                    {
                        vm.append_output(&val_str);
                    }
                }
            }
            "json_select_many" => {
                if vm.json_mode
                    && let Some(arr) = vm
                        .active_json_node()
                        .and_then(|n| n.get(arg1))
                        .and_then(|v| v.as_array())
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
                    vm.append_output(&vals.join(sep));
                }
            }
            "json_select_object" => {
                if vm.json_mode
                    && let Some(obj) = vm.active_json_node().and_then(|n| n.get(arg1)).cloned()
                {
                    vm.json_stack.push(JsonScope::Object { value: obj });
                }
            }
            "json_unselect_object" => {
                if matches!(vm.json_stack.last(), Some(JsonScope::Object { .. })) {
                    vm.json_stack.pop();
                }
            }
            "json_foreach" | "json_foreach_reverse" => {
                if vm.json_mode
                    && let Some(arr) = vm
                        .active_json_node()
                        .and_then(|n| n.get(arg1))
                        .and_then(|v| v.as_array())
                        .filter(|a| !a.is_empty())
                {
                    let mut items = arr.clone();
                    if op == "json_foreach_reverse" {
                        items.reverse();
                    }
                    vm.json_stack.push(JsonScope::Array {
                        items,
                        idx: 0,
                        start_pc: pc,
                    });
                } else {
                    let mut depth = 1usize;
                    while pc + 1 < cmds.len() && depth > 0 {
                        pc += 1;
                        let low = cmds[pc].to_ascii_lowercase();
                        if low.starts_with("json_foreach ")
                            || low.starts_with("json_foreach_reverse ")
                        {
                            depth += 1;
                        } else if low == "json_foreach_end" {
                            depth -= 1;
                        }
                    }
                }
            }
            "json_foreach_end" => {
                if let Some(JsonScope::Array { idx, items, start_pc }) = vm.json_stack.last_mut() {
                    if *idx + 1 < items.len() {
                        *idx += 1;
                        pc = *start_pc + 1;
                        continue;
                    } else {
                        vm.json_stack.pop();
                    }
                }
            }
            "json_foreach_counter" => {
                if let Some(JsonScope::Array { idx, .. }) = vm.json_stack.last() {
                    let s = (*idx + 1).to_string();
                    vm.append_output(&s);
                }
            }
            "if" | "ifnot" | "ifgreater" | "ifless" | "ifequal" | "iflonger" => {
                if !vm.eval_condition(op.as_str(), arg1) {
                    if let Some(&else_pc) = jumps.if_to_else.get(&pc) {
                        pc = else_pc + 1;
                        continue;
                    } else if let Some(&end_pc) = jumps.if_to_end.get(&pc) {
                        pc = end_pc + 1;
                        continue;
                    }
                }
            }
            "else" => {
                if let Some(&end_pc) = jumps.else_to_end.get(&pc) {
                    pc = end_pc + 1;
                    continue;
                }
            }
            "while" => {
                if let Some(&do_pc) = jumps.while_to_do.get(&pc)
                    && vm.cur_line < vm.lines.len()
                    && vm.current_slice().contains(arg1)
                {
                    pc = do_pc + 1;
                    continue;
                }
            }
            _ => {}
        }
        pc += 1;
    }

    vm.outputs
}

