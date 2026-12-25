use std::time::SystemTime;

/// Converts Unix epoch seconds (UTC) into `(year, month, day, hour, minute, second)`.
pub fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400) as u32;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, hour, min, sec)
}

pub fn format_unix_date(fmt: &str, unix_secs: i64) -> String {
    let (y, m, d, hh, mm, ss) = civil_from_unix(unix_secs);
    let f = if fmt.trim().is_empty() { "%Y-%m-%d" } else { fmt };
    let mut out = String::with_capacity(f.len() + 8);
    let bytes = f.as_bytes();
    let is_bare_boundary = |idx: usize, len: usize| -> bool {
        let prev_alpha = idx > 0 && bytes[idx - 1].is_ascii_alphabetic();
        let next_alpha = idx + len < bytes.len() && bytes[idx + len].is_ascii_alphabetic();
        !prev_alpha && !next_alpha
    };
    let mut i = 0usize;
    while i < bytes.len() {
        let rest = &f[i..];
        if rest.starts_with("%%") {
            out.push('%');
            i += 2;
        } else if rest.starts_with("%F") {
            out.push_str(&format!("{y:04}-{m:02}-{d:02}"));
            i += 2;
        } else if rest.starts_with("%T") {
            out.push_str(&format!("{hh:02}:{mm:02}:{ss:02}"));
            i += 2;
        } else if rest.starts_with("%Y") {
            out.push_str(&format!("{y:04}"));
            i += 2;
        } else if rest.starts_with("%y") {
            out.push_str(&format!("{:02}", y.rem_euclid(100)));
            i += 2;
        } else if rest.starts_with("%m") {
            out.push_str(&format!("{m:02}"));
            i += 2;
        } else if rest.starts_with("%d") {
            out.push_str(&format!("{d:02}"));
            i += 2;
        } else if rest.starts_with("%H") {
            out.push_str(&format!("{hh:02}"));
            i += 2;
        } else if rest.starts_with("%M") {
            out.push_str(&format!("{mm:02}"));
            i += 2;
        } else if rest.starts_with("%S") {
            out.push_str(&format!("{ss:02}"));
            i += 2;
        } else if rest.starts_with("yyyy") && is_bare_boundary(i, 4) {
            out.push_str(&format!("{y:04}"));
            i += 4;
        } else if rest.starts_with("MM") && is_bare_boundary(i, 2) {
            out.push_str(&format!("{m:02}"));
            i += 2;
        } else if rest.starts_with("dd") && is_bare_boundary(i, 2) {
            out.push_str(&format!("{d:02}"));
            i += 2;
        } else if rest.starts_with("HH") && is_bare_boundary(i, 2) {
            out.push_str(&format!("{hh:02}"));
            i += 2;
        } else if rest.starts_with("mm") && is_bare_boundary(i, 2) {
            out.push_str(&format!("{mm:02}"));
            i += 2;
        } else if rest.starts_with("ss") && is_bare_boundary(i, 2) {
            out.push_str(&format!("{ss:02}"));
            i += 2;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

pub fn format_system_time(st: std::io::Result<SystemTime>) -> String {
    let time = match st {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(error = %e, "Failed reading file system timestamp");
            return String::new();
        }
    };
    let dur = match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!(error = %e, "File system timestamp precedes UNIX_EPOCH");
            return String::new();
        }
    };
    format_unix_date("%Y-%m-%d %H:%M:%S", dur.as_secs() as i64)
}

pub fn parse_date_input_to_unix(raw: &str) -> Option<i64> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(ts) = t.parse::<i64>() {
        return Some(ts);
    }
    let (date_part, time_part) = t.split_once([' ', 'T']).unwrap_or((t, ""));
    let mut dp = date_part.split('-');
    let y: i64 = dp.next()?.parse().ok()?;
    let m: i64 = dp.next().unwrap_or("1").parse().ok()?;
    let d: i64 = dp.next().unwrap_or("1").parse().ok()?;
    if dp.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let (hh, mm, ss) = if !time_part.is_empty() {
        let mut tp = time_part.trim_end_matches('Z').split(':');
        let parse_opt_part = |part: Option<&str>| -> Option<i64> {
            match part {
                Some(s) if !s.trim().is_empty() => s.trim().parse::<i64>().ok(),
                Some(_) => None,
                None => Some(0),
            }
        };
        let hh = parse_opt_part(tp.next())?;
        let mm = parse_opt_part(tp.next())?;
        let ss = parse_opt_part(tp.next())?;
        if tp.next().is_some()
            || !(0..=23).contains(&hh)
            || !(0..=59).contains(&mm)
            || !(0..=59).contains(&ss)
        {
            return None;
        }
        (hh, mm, ss)
    } else {
        (0, 0, 0)
    };
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let m_adj = (if m > 2 { m - 3 } else { m + 9 }) as u64;
    let doy = (153 * m_adj + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + (doe as i64) - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

