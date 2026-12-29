use std::cell::RefCell;
use std::collections::HashMap;

use regex::{Regex, RegexBuilder};

use super::eval::{EvalState, TemplateArg, TemplateContext};
use super::rename::sanitize_segment_with;
use crate::core::date::{format_unix_date, parse_date_input_to_unix};
use crate::core::text_util::{cmp_ignore_case, levenshtein_distance};

thread_local! {
    static REGEXP_CACHE: RefCell<HashMap<(String, bool), Option<Regex>>> =
        RefCell::new(HashMap::new());
}

fn eval_cached_regexp(pattern: &str, ci: bool, val: &str, repl: &str) -> String {
    REGEXP_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if map.len() > 64 {
            map.clear();
        }
        let key = (pattern.to_string(), ci);
        let entry = map.entry(key).or_insert_with(|| {
            match RegexBuilder::new(pattern).case_insensitive(ci).build() {
                Ok(re) => Some(re),
                Err(e) => {
                    tracing::warn!(pattern = %pattern, error = %e, "Invalid $regexp pattern in template");
                    None
                }
            }
        });
        match entry {
            Some(re) => re.replace_all(val, repl).into_owned(),
            None => val.to_string(),
        }
    })
}

fn next_pseudo_rand() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut z = nanos ^ seq.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn to_ansi_compat(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            'ő' | 'ö' | 'ó' => Some('o'),
            'Ő' | 'Ö' | 'Ó' => Some('O'),
            'ű' | 'ü' | 'ú' => Some('u'),
            'Ű' | 'Ü' | 'Ú' => Some('U'),
            'á' => Some('a'),
            'Á' => Some('A'),
            'é' => Some('e'),
            'É' => Some('E'),
            'í' => Some('i'),
            'Í' => Some('I'),
            '’' | '‘' => Some('\''),
            '“' | '”' => Some('"'),
            '–' | '—' => Some('-'),
            c if (c as u32) <= 0xFF => Some(c),
            _ => None,
        };
        if let Some(c) = mapped {
            out.push(c);
        }
    }
    out
}

fn eval_caps(input: &str, extra_triggers: &str, preserve_upper: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cap_next = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if cap_next || (preserve_upper && ch.is_uppercase()) {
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
            cap_next = if extra_triggers.is_empty() {
                !matches!(ch, '\'' | '’')
            } else {
                ch.is_whitespace() || extra_triggers.contains(ch)
            };
        }
    }
    out
}

fn cmp_values(a: &str, b: &str) -> std::cmp::Ordering {
    if let (Ok(na), Ok(nb)) = (a.trim().parse::<i64>(), b.trim().parse::<i64>()) {
        na.cmp(&nb)
    } else {
        a.to_lowercase().cmp(&b.to_lowercase())
    }
}

fn eval_int_arg<A: TemplateArg>(
    ctx: TemplateContext<'_>,
    args: &[A],
    idx: usize,
    fallback: i64,
    fn_name: &str,
    state: &mut EvalState,
) -> i64 {
    args.get(idx)
        .map(|x| {
            let raw = eval_arg(ctx, x, false, state);
            let trimmed = raw.trim();
            match trimmed.parse::<i64>() {
                Ok(v) => v,
                Err(e) if !trimmed.is_empty() => {
                    tracing::warn!(func = %fn_name, arg = %trimmed, error = %e, "Invalid integer operand");
                    fallback
                }
                Err(_) => fallback,
            }
        })
        .unwrap_or(fallback)
}

fn format_duration_value(raw_val: &str, unit: &str, show_hours: bool, show_ms: bool) -> String {
    let trimmed = raw_val.trim();
    let num: f64 = match trimmed.parse::<f64>() {
        Ok(v) => v.max(0.0),
        Err(e) => {
            if !trimmed.is_empty() {
                tracing::warn!(raw = %trimmed, error = %e, "Invalid numeric duration in $fmtduration");
            }
            0.0
        }
    };
    let total_ms = match unit {
        "m" => (num * 60_000.0).round() as u64,
        "ms" => num.round() as u64,
        _ => (num * 1000.0).round() as u64,
    };
    let ms_part = total_ms % 1000;
    let total_secs = total_ms / 1000;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    let base = if show_hours || h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    };
    if show_ms {
        format!("{base}.{ms_part:03}")
    } else {
        base
    }
}

fn format_thousands_num(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let (sign, rest) = if let Some(r) = s.strip_prefix('-') {
        ("-", r)
    } else {
        ("", s)
    };
    let (int_part, frac_part) = match rest.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (rest, None),
    };
    if int_part.is_empty() || !int_part.bytes().all(|b| b.is_ascii_digit()) {
        return s.to_string();
    }
    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3 + 1);
    for (idx, ch) in int_part.chars().enumerate() {
        if idx > 0 && (int_part.len() - idx) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    match frac_part {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

fn dedup_delimited(val: &str, sep: &str, ci: bool) -> String {
    if sep.is_empty() {
        return val.to_string();
    }
    let mut seen = std::collections::HashSet::new();
    let mut kept = Vec::new();
    for part in val.split(sep) {
        let key = if ci {
            part.to_lowercase()
        } else {
            part.to_string()
        };
        if seen.insert(key) {
            kept.push(part);
        }
    }
    kept.join(sep)
}

#[inline]
fn eval_arg<A: TemplateArg>(
    ctx: TemplateContext<'_>,
    arg: &A,
    pad_track: bool,
    state: &mut EvalState,
) -> String {
    arg.eval_with(ctx, pad_track, state)
}

/// Evaluates an Mp3tag-compatible `$fn(...)` template function.
pub(super) fn eval_function_args<A: TemplateArg>(
    name_lower: &str,
    orig_name: &str,
    raw_args: &str,
    args: &[A],
    ctx: TemplateContext<'_>,
    state: &mut EvalState,
) -> String {
    let pad = ctx.pad_track;
    match name_lower {
        "puts" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let val = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !key.is_empty() {
                state.vars.insert(key, val);
            }
            String::new()
        }
        "put" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            let val = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !key.is_empty() {
                state.vars.insert(key, val.clone());
            }
            val
        }
        "get" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            state.vars.get(&key).cloned().unwrap_or_default()
        }
        "num" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let width = args
                .get(1)
                .and_then(|w| eval_arg(ctx, w, false, state).trim().parse::<usize>().ok())
                .unwrap_or(2)
                .clamp(1, 12);
            if let Ok(n) = val.trim().parse::<u64>() {
                format!("{n:0width$}")
            } else {
                val
            }
        }
        "pad" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let width = args
                .get(1)
                .and_then(|w| eval_arg(ctx, w, false, state).trim().parse::<usize>().ok())
                .unwrap_or(2)
                .clamp(1, 64);
            let fill = args
                .get(2)
                .map(|c| eval_arg(ctx, c, false, state))
                .and_then(|s| s.chars().next())
                .unwrap_or('0');
            let char_len = val.chars().count();
            if char_len >= width {
                val
            } else {
                let mut out = String::with_capacity(width);
                for _ in 0..(width - char_len) {
                    out.push(fill);
                }
                out.push_str(&val);
                out
            }
        }
        "lower" => args
            .first()
            .map(|a| eval_arg(ctx, a, pad, state))
            .unwrap_or_default()
            .to_lowercase(),
        "upper" => args
            .first()
            .map(|a| eval_arg(ctx, a, pad, state))
            .unwrap_or_default()
            .to_uppercase(),
        "caps" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let triggers = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            eval_caps(&val, &triggers, false)
        }
        "caps2" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let triggers = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            eval_caps(&val, &triggers, true)
        }
        "caps3" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let mut chars = val.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    let mut out: String = first.to_uppercase().collect();
                    out.push_str(&chars.as_str().to_lowercase());
                    out
                }
            }
        }
        "trim" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            match args.get(1).map(|c| eval_arg(ctx, c, false, state)) {
                Some(chars) if !chars.is_empty() => {
                    let pat: Vec<char> = chars.chars().collect();
                    val.trim_matches(pat.as_slice()).to_string()
                }
                _ => val.trim().to_string(),
            }
        }
        "trimleft" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            match args.get(1).map(|c| eval_arg(ctx, c, false, state)) {
                Some(chars) if !chars.is_empty() => {
                    let pat: Vec<char> = chars.chars().collect();
                    val.trim_start_matches(pat.as_slice()).to_string()
                }
                _ => val.trim_start().to_string(),
            }
        }
        "trimright" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            match args.get(1).map(|c| eval_arg(ctx, c, false, state)) {
                Some(chars) if !chars.is_empty() => {
                    let pat: Vec<char> = chars.chars().collect();
                    val.trim_end_matches(pat.as_slice()).to_string()
                }
                _ => val.trim_end().to_string(),
            }
        }
        "left" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            val.chars().take(n).collect()
        }
        "right" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            let total = val.chars().count();
            val.chars().skip(total.saturating_sub(n)).collect()
        }
        "cutleft" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            val.chars().skip(n).collect()
        }
        "cutright" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            let total = val.chars().count();
            val.chars().take(total.saturating_sub(n)).collect()
        }
        "mid" | "substr" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let start_1 = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(1)
                .max(1);
            if let Some(len_arg) = args.get(2) {
                let len = eval_arg(ctx, len_arg, false, state)
                    .trim()
                    .parse::<usize>()
                    .unwrap_or(0);
                val.chars().skip(start_1 - 1).take(len).collect()
            } else {
                val.chars().skip(start_1 - 1).collect()
            }
        }
        "distance" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            levenshtein_distance(&a, &b).to_string()
        }
        "fmtdate" => {
            let fmt = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let raw = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            match parse_date_input_to_unix(&raw) {
                Some(ts) => format_unix_date(&fmt, ts),
                None => raw,
            }
        }
        "rand" => {
            let max_val = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<u64>().ok())
                .filter(|&m| m > 0);
            let r = next_pseudo_rand();
            match max_val {
                Some(m) => (r % m).to_string(),
                None => (r % 100_000).to_string(),
            }
        }
        "columnnames" => {
            let prefix = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let suffix = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_else(|| "\t".to_string());
            ctx.column_headers
                .map(|cols| {
                    cols.iter()
                        .map(|c| format!("{prefix}{c}{suffix}"))
                        .collect::<String>()
                })
                .unwrap_or_default()
        }
        "columnvalues" => {
            let prefix = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let suffix = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_else(|| "\t".to_string());
            ctx.column_values
                .map(|vals| {
                    vals.iter()
                        .map(|v| format!("{prefix}{v}{suffix}"))
                        .collect::<String>()
                })
                .unwrap_or_default()
        }
        "len" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            val.chars().count().to_string()
        }
        "reverse" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            val.chars().rev().collect()
        }
        "char" => {
            let code = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<u32>().ok())
                .unwrap_or(0);
            char::from_u32(code).map(|c| c.to_string()).unwrap_or_default()
        }
        "ansi" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            to_ansi_compat(&val)
        }
        "fmtduration" => {
            let raw_val = args
                .first()
                .map(|x| eval_arg(ctx, x, false, state))
                .unwrap_or_default();
            let unit = args
                .get(1)
                .map(|x| eval_arg(ctx, x, false, state).trim().to_ascii_lowercase())
                .unwrap_or_else(|| "s".to_string());
            let show_hours = args
                .get(2)
                .map(|x| eval_arg(ctx, x, false, state).trim() == "1")
                .unwrap_or(false);
            let show_ms = args
                .get(3)
                .map(|x| eval_arg(ctx, x, false, state).trim() == "1")
                .unwrap_or(false);
            format_duration_value(&raw_val, &unit, show_hours, show_ms)
        }
        "dedup" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let ci = args
                .get(2)
                .map(|a| eval_arg(ctx, a, false, state).trim() == "1")
                .unwrap_or(false);
            dedup_delimited(&val, &sep, ci)
        }
        "isdigit" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if val.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "stricmp" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if a.to_lowercase() == b.to_lowercase() {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "strcmp" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if a == b {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "min" => args
            .iter()
            .filter_map(|a| eval_arg(ctx, a, false, state).trim().parse::<i64>().ok())
            .min()
            .map(|n| n.to_string())
            .unwrap_or_default(),
        "max" => args
            .iter()
            .filter_map(|a| eval_arg(ctx, a, false, state).trim().parse::<i64>().ok())
            .max()
            .map(|n| n.to_string())
            .unwrap_or_default(),
        "strstr" | "strchr" => {
            let hay = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let needle = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if needle.is_empty() {
                "0".to_string()
            } else if let Some(byte_idx) = hay.find(&needle) {
                (hay[..byte_idx].chars().count() + 1).to_string()
            } else {
                "0".to_string()
            }
        }
        "strrchr" | "strrstr" => {
            let hay = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let needle = args
                .get(1)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if needle.is_empty() {
                "0".to_string()
            } else if let Some(byte_idx) = hay.rfind(&needle) {
                (hay[..byte_idx].chars().count() + 1).to_string()
            } else {
                "0".to_string()
            }
        }
        "fmtnum" => {
            let raw = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            format_thousands_num(raw.trim())
        }
        "getenv" => {
            let key = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let trimmed = key.trim();
            if trimmed.eq_ignore_ascii_case("KRATEAPP")
                || trimmed.eq_ignore_ascii_case("MP3TAGAPP")
            {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.display().to_string()))
                    .unwrap_or_default()
            } else if trimmed.eq_ignore_ascii_case("KRATEAPPDATA")
                || trimmed.eq_ignore_ascii_case("MP3TAGAPPDATA")
            {
                crate::core::platform::app_config_dir("")
                    .display()
                    .to_string()
            } else if trimmed.is_empty() {
                String::new()
            } else {
                std::env::var(trimmed).unwrap_or_default()
            }
        }
        "ord" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            val.chars()
                .next()
                .map(|c| (c as u32).to_string())
                .unwrap_or_default()
        }
        "sort" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            if sep.is_empty() {
                let mut chars: Vec<char> = val.chars().collect();
                chars.sort_by(|a, b| {
                    a.to_lowercase()
                        .cmp(b.to_lowercase())
                        .then_with(|| a.cmp(b))
                });
                chars.into_iter().collect()
            } else {
                let mut parts: Vec<&str> = val.split(&sep).collect();
                parts.sort_by(|a, b| cmp_ignore_case(a, b));
                parts.join(&sep)
            }
        }
        "uuid" => {
            let r1 = next_pseudo_rand();
            let r2 = next_pseudo_rand();
            let b = [
                (r1 >> 56) as u8,
                (r1 >> 48) as u8,
                (r1 >> 40) as u8,
                (r1 >> 32) as u8,
                (r1 >> 24) as u8,
                (r1 >> 16) as u8,
                (((r1 >> 8) as u8) & 0x0f) | 0x40,
                r1 as u8,
                (((r2 >> 56) as u8) & 0x3f) | 0x80,
                (r2 >> 48) as u8,
                (r2 >> 40) as u8,
                (r2 >> 32) as u8,
                (r2 >> 24) as u8,
                (r2 >> 16) as u8,
                (r2 >> 8) as u8,
                r2 as u8,
            ];
            format!(
                "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
                b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
                b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
            )
        }
        "replace" => {
            let mut val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let mut idx = 1;
            while idx + 1 < args.len() {
                let from = eval_arg(ctx, &args[idx], pad, state);
                let to = eval_arg(ctx, &args[idx + 1], pad, state);
                if !from.is_empty() {
                    val = val.replace(&from, &to);
                }
                idx += 2;
            }
            val
        }
        "regexp" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let pattern = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let repl = args
                .get(2)
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let ci = args
                .get(3)
                .map(|a| eval_arg(ctx, a, false, state).trim() == "1")
                .unwrap_or(false);
            if pattern.is_empty() {
                return val;
            }
            eval_cached_regexp(&pattern, ci, &val, &repl)
        }
        "validate" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let repl = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| "_".to_string());
            sanitize_segment_with(&val, &repl)
        }
        "repeat" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0)
                .min(256);
            val.repeat(n)
        }
        "if" => {
            let cond = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !cond.trim().is_empty() {
                args.get(1)
                    .map(|a| eval_arg(ctx, a, pad, state))
                    .unwrap_or_default()
            } else {
                args.get(2)
                    .map(|a| eval_arg(ctx, a, pad, state))
                    .unwrap_or_default()
            }
        }
        "if2" => {
            let primary = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if !primary.trim().is_empty() {
                primary
            } else {
                args.get(1)
                    .map(|a| eval_arg(ctx, a, pad, state))
                    .unwrap_or_default()
            }
        }
        "ifgreater" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Greater {
                args.get(2)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            } else {
                args.get(3)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            }
        }
        "iflonger" => {
            let s = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let n = args
                .get(1)
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<usize>().ok())
                .unwrap_or(0);
            if s.chars().count() > n {
                args.get(2)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            } else {
                args.get(3)
                    .map(|x| eval_arg(ctx, x, pad, state))
                    .unwrap_or_default()
            }
        }
        "eql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Equal {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "neql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) != std::cmp::Ordering::Equal {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "grtr" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Greater {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "less" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) == std::cmp::Ordering::Less {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "geql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) != std::cmp::Ordering::Less {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "leql" => {
            let a = args
                .first()
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            let b = args
                .get(1)
                .map(|x| eval_arg(ctx, x, pad, state))
                .unwrap_or_default();
            if cmp_values(&a, &b) != std::cmp::Ordering::Greater {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "odd" => {
            let n = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(0);
            if n.rem_euclid(2) != 0 {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "even" => {
            let n = args
                .first()
                .and_then(|x| eval_arg(ctx, x, false, state).trim().parse::<i64>().ok())
                .unwrap_or(1);
            if n.rem_euclid(2) == 0 {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "and" => {
            let ok = args
                .iter()
                .all(|a| !eval_arg(ctx, a, pad, state).trim().is_empty());
            if ok { "1".to_string() } else { String::new() }
        }
        "or" => {
            let ok = args
                .iter()
                .any(|a| !eval_arg(ctx, a, pad, state).trim().is_empty());
            if ok { "1".to_string() } else { String::new() }
        }
        "not" => {
            let val = args
                .first()
                .map(|a| eval_arg(ctx, a, pad, state))
                .unwrap_or_default();
            if val.trim().is_empty() {
                "1".to_string()
            } else {
                String::new()
            }
        }
        "add" => {
            let mut sum = 0i64;
            for a in args {
                let raw = eval_arg(ctx, a, false, state);
                let trimmed = raw.trim();
                match trimmed.parse::<i64>() {
                    Ok(v) => sum = sum.saturating_add(v),
                    Err(e) if !trimmed.is_empty() => {
                        tracing::warn!(arg = %trimmed, error = %e, "Invalid integer operand in $add");
                    }
                    Err(_) => {}
                }
            }
            sum.to_string()
        }
        "sub" => {
            let mut acc = eval_int_arg(ctx, args, 0, 0, "sub", state);
            for idx in 1..args.len() {
                acc = acc.saturating_sub(eval_int_arg(ctx, args, idx, 0, "sub", state));
            }
            acc.to_string()
        }
        "mul" => {
            let mut prod = 1i64;
            for a in args {
                let raw = eval_arg(ctx, a, false, state);
                let trimmed = raw.trim();
                match trimmed.parse::<i64>() {
                    Ok(v) => prod = prod.saturating_mul(v),
                    Err(e) if !trimmed.is_empty() => {
                        tracing::warn!(arg = %trimmed, error = %e, "Invalid integer operand in $mul");
                    }
                    Err(_) => {}
                }
            }
            prod.to_string()
        }
        "div" => {
            let a = eval_int_arg(ctx, args, 0, 0, "div", state);
            let b = eval_int_arg(ctx, args, 1, 1, "div", state);
            if b == 0 {
                tracing::warn!(dividend = a, "Division by zero in $div");
                "0".to_string()
            } else {
                (a / b).to_string()
            }
        }
        "mod" => {
            let a = eval_int_arg(ctx, args, 0, 0, "mod", state);
            let b = eval_int_arg(ctx, args, 1, 1, "mod", state);
            if b == 0 {
                tracing::warn!(dividend = a, "Modulo by zero in $mod");
                "0".to_string()
            } else {
                (a % b).to_string()
            }
        }
        "meta" => {
            let field = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let vals = ctx.tags.get_any_values(&field);
            if let Some(idx_raw) = args.get(1)
                && let Ok(idx) = eval_arg(ctx, idx_raw, false, state).trim().parse::<usize>()
            {
                vals.get(idx).cloned().unwrap_or_default()
            } else {
                vals.join(", ")
            }
        }
        "meta_sep" => {
            let field = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| ", ".to_string());
            ctx.tags.get_any_values(&field).join(&sep)
        }
        "list" => {
            let prefix = args
                .first()
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_default();
            let sep = args
                .get(1)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| ": ".to_string());
            let suffix = args
                .get(2)
                .map(|a| eval_arg(ctx, a, false, state))
                .unwrap_or_else(|| "\n".to_string());
            let val_limit = args
                .get(3)
                .and_then(|a| eval_arg(ctx, a, false, state).trim().parse::<usize>().ok());
            let mut out = String::new();
            for (k, v) in ctx.tags.all_entries() {
                if k.starts_with('_')
                    || matches!(
                        k.to_ascii_uppercase().as_str(),
                        "METADATA_BLOCK_PICTURE" | "APIC"
                    )
                {
                    continue;
                }
                let val = match val_limit {
                    Some(lim) if lim > 0 && v.chars().count() > lim => {
                        let mut s: String = v.chars().take(lim).collect();
                        s.push_str("...");
                        s
                    }
                    _ => v,
                };
                out.push_str(&prefix);
                out.push_str(&k);
                out.push_str(&sep);
                out.push_str(&val);
                out.push_str(&suffix);
            }
            out
        }
        _ => {
            tracing::debug!(func = %orig_name, "Unknown template function; emitting verbatim");
            format!("${orig_name}({raw_args})")
        }
    }
}

