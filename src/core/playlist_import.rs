use std::path::{Path, PathBuf};

fn resolve_playlist_entry(base_dir: Option<&Path>, raw: &str) -> PathBuf {
    let cleaned = raw.trim();
    let p = Path::new(cleaned);
    if p.is_absolute() {
        p.to_path_buf()
    } else if let Some(dir) = base_dir {
        dir.join(p)
    } else {
        p.to_path_buf()
    }
}

fn parse_cue_file_paths_str(content: &str, base_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for line in content.lines() {
        let l = line.trim().trim_start_matches('\u{FEFF}');
        if !l.to_ascii_uppercase().starts_with("FILE ") {
            continue;
        }
        let rest = l[5..].trim();
        let file_ref = if let Some(after_q) = rest.strip_prefix('"') {
            after_q.split('"').next().unwrap_or("")
        } else {
            rest.split_whitespace().next().unwrap_or("")
        };
        if !file_ref.is_empty() {
            let resolved = resolve_playlist_entry(base_dir, file_ref);
            if seen.insert(resolved.clone()) {
                out.push(resolved);
            }
        }
    }
    out
}

/// Parses `.m3u`, `.m3u8`, `.pls`, or `.cue` files into referenced audio track paths.
pub fn parse_playlist_or_cue_paths(playlist_path: &Path) -> Result<Vec<PathBuf>, String> {
    let content = std::fs::read_to_string(playlist_path)
        .map_err(|e| format!("Failed to read playlist '{}': {e}", playlist_path.display()))?;
    let base_dir = playlist_path.parent();
    let ext = playlist_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "cue" {
        return Ok(parse_cue_file_paths_str(&content, base_dir));
    }

    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    match ext.as_str() {
        "pls" => {
            for line in content.lines() {
                let l = line.trim();
                if let Some((k, v)) = l.split_once('=')
                    && k.trim().to_ascii_lowercase().starts_with("file")
                    && !v.trim().is_empty()
                {
                    let resolved = resolve_playlist_entry(base_dir, v);
                    if seen.insert(resolved.clone()) {
                        out.push(resolved);
                    }
                }
            }
        }
        _ => {
            // M3U / M3U8
            for line in content.lines() {
                let l = line.trim().trim_start_matches('\u{FEFF}');
                if l.is_empty() || l.starts_with('#') {
                    continue;
                }
                let resolved = resolve_playlist_entry(base_dir, l);
                if seen.insert(resolved.clone()) {
                    out.push(resolved);
                }
            }
        }
    }

    Ok(out)
}

