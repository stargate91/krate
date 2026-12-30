use std::path::{Path, PathBuf};

pub fn export_script_presets() -> &'static [(&'static str, &'static str)] {
    &[
        (
            "Markdown Album Catalog",
            "$filename(catalog.md,utf-8)\n# Music Catalog (%_total_files% tracks)\n\n\
            $loop(%albumartist%)\n## $if2(%albumartist%,%artist%)\n\
            $loop(%album%)\n### %album%[ (%year%)]\n\
            $loop(%track%)- %track%. %title% (%_length%)\n$loopend()\n\
            $loopend()\n$loopend()",
        ),
        (
            "Unique Artists Summary",
            "$filename(artists.txt,utf-8)\n$loop(%artist%,1)%artist%\n$loopend()",
        ),
        (
            "Simple Tab-Separated",
            "%track%\t%artist%\t%album%\t%title%\t%_length%\n",
        ),
    ]
}

pub fn default_export_configs_dir() -> PathBuf {
    crate::core::platform::app_config_dir("export")
}

pub fn load_export_templates(dir_override: Option<&Path>) -> Vec<(String, String)> {
    let dir = dir_override
        .map(Path::to_path_buf)
        .unwrap_or_else(default_export_configs_dir);
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return out,
        Err(e) => {
            tracing::warn!(dir = %dir.display(), error = %e, "Failed reading export templates directory");
            return out;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!(dir = %dir.display(), error = %e, "Failed reading export template directory entry");
                continue;
            }
        };
        let p = entry.path();
        let is_tpl = p
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("txt"));
        if is_tpl && let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
            match std::fs::read_to_string(&p) {
                Ok(text) => out.push((stem.to_string(), text)),
                Err(e) => {
                    tracing::warn!(path = %p.display(), error = %e, "Failed reading export template file");
                }
            }
        }
    }
    out.sort_by_key(|a| a.0.to_lowercase());
    out
}

