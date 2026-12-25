use std::collections::HashMap;

/// Expands `#[name]#` and `%name%` settings placeholders in an Mp3tag `.src` script.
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

pub(super) fn tokenize_cmd_args(line: &str) -> Vec<String> {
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

pub(super) struct CompiledCmd {
    pub raw: String,
    pub op: String,
    pub args: Vec<String>,
}

pub(super) struct JumpTable {
    pub if_to_else: HashMap<usize, usize>,
    pub if_to_end: HashMap<usize, usize>,
    pub else_to_end: HashMap<usize, usize>,
    pub while_to_do: HashMap<usize, usize>,
}

impl JumpTable {
    pub fn build(cmds: &[CompiledCmd]) -> Self {
        let mut if_to_else = HashMap::new();
        let mut if_to_end = HashMap::new();
        let mut else_to_end = HashMap::new();
        let mut do_stack: Vec<usize> = Vec::new();
        let mut if_stack: Vec<(usize, Option<usize>)> = Vec::new();
        let mut while_to_do = HashMap::new();

        for (idx, c) in cmds.iter().enumerate() {
            match c.op.as_str() {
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

pub(super) fn compile_src_commands(
    script: &str,
    settings_overrides: &HashMap<String, String>,
) -> (Vec<CompiledCmd>, JumpTable) {
    let expanded = apply_src_settings_placeholders(script, settings_overrides);
    let cmds: Vec<CompiledCmd> = expanded
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = tokenize_cmd_args(l);
            if parts.is_empty() {
                None
            } else {
                let op = parts.remove(0).to_ascii_lowercase();
                Some(CompiledCmd {
                    raw: l.to_string(),
                    op,
                    args: parts,
                })
            }
        })
        .collect();
    let jumps = JumpTable::build(&cmds);
    (cmds, jumps)
}

