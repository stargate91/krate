use std::path::Path;

use crate::core::settings::AppSettings;

pub fn export_full_config_zip(settings: &AppSettings, dest_zip: &Path) -> Result<usize, String> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let json = settings.export_settings_json()?;
    entries.push(("krate_settings.json".to_string(), json.into_bytes()));

    let collect_dir = |dir: std::path::PathBuf,
                       prefix: &str,
                       exts: &[&str],
                       out: &mut Vec<(String, Vec<u8>)>|
     -> Result<(), String> {
        let rd = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => {
                return Err(format!(
                    "Failed to list config directory '{}': {e}",
                    dir.display()
                ));
            }
        };
        for ent in rd {
            let ent = ent.map_err(|e| {
                format!("Failed reading entry in '{}': {e}", dir.display())
            })?;
            let p = ent.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| exts.iter().any(|x| ext.eq_ignore_ascii_case(x)))
                && let Some(fname) = p.file_name().and_then(|s| s.to_str())
            {
                let bytes = std::fs::read(&p).map_err(|e| {
                    format!("Failed to read config file '{}': {e}", p.display())
                })?;
                out.push((format!("{prefix}/{fname}"), bytes));
            }
        }
        Ok(())
    };

    collect_dir(
        crate::core::export::default_export_configs_dir(),
        "export",
        &["txt"],
        &mut entries,
    )?;
    collect_dir(
        crate::core::websources::default_websources_dir(),
        "websources",
        &["json"],
        &mut entries,
    )?;

    let count = entries.len();
    let zip_bytes = crate::core::zip_io::write_zip_stored(&entries);
    std::fs::write(dest_zip, zip_bytes)
        .map_err(|e| format!("Failed to write ZIP '{}': {e}", dest_zip.display()))?;
    Ok(count)
}

pub fn import_full_config_zip(src_zip: &Path) -> Result<(AppSettings, usize), String> {
    let bytes = std::fs::read(src_zip)
        .map_err(|e| format!("Failed to read ZIP '{}': {e}", src_zip.display()))?;
    let entries = crate::core::zip_io::read_zip_entries(&bytes)?;
    let mut settings: Option<AppSettings> = None;
    let mut restored = 0usize;

    for (name, data) in entries {
        let Some(rel) = crate::core::zip_io::sanitize_zip_rel_path(&name) else {
            return Err(format!("Unsafe or invalid path in backup ZIP: '{name}'"));
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str == "krate_settings.json" {
            let text = String::from_utf8(data)
                .map_err(|e| format!("Invalid UTF-8 in krate_settings.json: {e}"))?;
            settings = Some(AppSettings::import_settings_json(&text)?);
            restored += 1;
            continue;
        }
        let target_dir = if let Some(rest) = rel_str.strip_prefix("export/") {
            Some((crate::core::export::default_export_configs_dir(), rest))
        } else {
            rel_str
                .strip_prefix("websources/")
                .map(|rest| (crate::core::websources::default_websources_dir(), rest))
        };
        if let Some((dir, fname)) = target_dir
            && let Some(safe_name) = Path::new(fname).file_name()
        {
            std::fs::create_dir_all(&dir).map_err(|e| {
                format!("Failed to create config directory '{}': {e}", dir.display())
            })?;
            let out_path = dir.join(safe_name);
            std::fs::write(&out_path, &data).map_err(|e| {
                format!("Failed to write restored config file '{}': {e}", out_path.display())
            })?;
            restored += 1;
        } else {
            tracing::warn!(entry = %rel_str, "Skipping unrecognized entry in config backup ZIP");
        }
    }

    let mut parsed = settings.ok_or_else(|| {
        "Backup archive is missing 'krate_settings.json'.".to_string()
    })?;
    parsed.normalize();
    Ok((parsed, restored))
}

