use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::ImageFormat;

use crate::core::model::{CoverArt, CoverKind};

pub const COVER_IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif"];

pub fn is_supported_cover_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            COVER_IMAGE_EXTS
                .iter()
                .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        })
}

pub fn load_cover_from_image_file(path: &Path) -> Result<CoverArt, String> {
    load_cover_from_image_file_typed(path, CoverKind::Front)
}

pub fn load_cover_from_image_file_typed(path: &Path, pic_type: CoverKind) -> Result<CoverArt, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read image: {e}"))?;
    let reader = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| format!("Invalid or unsupported image file: {e}"))?;
    let guessed_fmt = reader.format();
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| format!("Invalid or unsupported image file: {e}"))?;
    let mime = match guessed_fmt {
        Some(ImageFormat::Png) => "image/png",
        Some(ImageFormat::Gif) => "image/gif",
        Some(ImageFormat::Bmp) => "image/bmp",
        Some(ImageFormat::WebP) => "image/webp",
        Some(ImageFormat::Jpeg) => "image/jpeg",
        Some(other) => {
            return Err(format!("Unsupported cover image format: {other:?}"));
        }
        None => {
            return Err("Could not detect cover image format.".to_string());
        }
    };

    Ok(CoverArt {
        pic_type,
        mime_type: mime.to_string(),
        description: String::new(),
        data: std::sync::Arc::new(bytes),
        width: Some(w),
        height: Some(h),
    })
}

/// Simple case-insensitive glob match supporting `*` and `?` wildcards.
pub fn wildcard_matches_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Resolves an image path (direct or `*`/`?` glob inside `track_dir`, sorted alphabetically) for cover import.
pub fn resolve_cover_import_path(track_dir: &Path, pattern: &str) -> Option<PathBuf> {
    let pat = pattern.trim();
    if pat.is_empty() {
        return None;
    }
    let direct = if Path::new(pat).is_absolute() {
        PathBuf::from(pat)
    } else {
        track_dir.join(pat)
    };
    if direct.is_file() {
        return Some(direct);
    }
    if pat.contains(['*', '?']) {
        let pat_path = Path::new(pat);
        let search_dir = match pat_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            Some(rel) if rel.is_absolute() => rel.to_path_buf(),
            Some(rel) => track_dir.join(rel),
            None => track_dir.to_path_buf(),
        };
        let file_glob = pat_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(pat);
        match fs::read_dir(&search_dir) {
            Ok(entries) => {
                let mut candidates: Vec<PathBuf> = entries
                    .filter_map(|res| match res {
                        Ok(e) => Some(e.path()),
                        Err(e) => {
                            tracing::warn!(dir = %search_dir.display(), error = %e, "Failed reading cover glob directory entry");
                            None
                        }
                    })
                    .filter(|p| {
                        p.is_file()
                            && is_supported_cover_image_path(p)
                            && p.file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|name| wildcard_matches_ci(file_glob, name))
                    })
                    .collect();
                candidates.sort();
                return candidates.into_iter().next();
            }
            Err(e) => {
                tracing::debug!(dir = %search_dir.display(), error = %e, "Failed to search cover glob directory");
            }
        }
    }
    None
}

