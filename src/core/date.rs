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
    f.replace("%F", &format!("{y:04}-{m:02}-{d:02}"))
        .replace("%T", &format!("{hh:02}:{mm:02}:{ss:02}"))
        .replace("%Y", &format!("{y:04}"))
        .replace("%y", &format!("{:02}", y.rem_euclid(100)))
        .replace("%m", &format!("{m:02}"))
        .replace("%d", &format!("{d:02}"))
        .replace("%H", &format!("{hh:02}"))
        .replace("%M", &format!("{mm:02}"))
        .replace("%S", &format!("{ss:02}"))
        .replace("yyyy", &format!("{y:04}"))
        .replace("MM", &format!("{m:02}"))
        .replace("dd", &format!("{d:02}"))
        .replace("HH", &format!("{hh:02}"))
        .replace("mm", &format!("{mm:02}"))
        .replace("ss", &format!("{ss:02}"))
}

pub fn format_system_time(st: std::io::Result<SystemTime>) -> String {
    let Ok(time) = st else {
        return String::new();
    };
    let Ok(dur) = time.duration_since(std::time::UNIX_EPOCH) else {
        return String::new();
    };
    format_unix_date("%Y-%m-%d %H:%M:%S", dur.as_secs() as i64)
}

pub fn parse_date_input_to_unix(raw: &str) -> Option<i64> {
    let t = raw.trim();
    if let Ok(ts) = t.parse::<i64>() {
        return Some(ts);
    }
    let (date_part, time_part) = t.split_once([' ', 'T']).unwrap_or((t, ""));
    let mut dp = date_part.split('-');
    let y: i64 = dp.next()?.parse().ok()?;
    let m: i64 = dp.next().unwrap_or("1").parse().ok()?;
    let d: i64 = dp.next().unwrap_or("1").parse().ok()?;
    let (hh, mm, ss) = if !time_part.is_empty() {
        let mut tp = time_part.trim_end_matches('Z').split(':');
        (
            tp.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
            tp.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
            tp.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0),
        )
    } else {
        (0, 0, 0)
    };
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = (y_adj - era * 400) as u64;
    let m_adj = (if m > 2 { m - 3 } else { m + 9 }) as u64;
    let doy = (153 * m_adj + 2) / 5 + (d.max(1) as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + (doe as i64) - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

