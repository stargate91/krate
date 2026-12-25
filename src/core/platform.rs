#[cfg(windows)]
pub fn register_windows_explorer_menu(enable: bool) -> Result<(), String> {
    use std::process::Command;
    let exe = std::env::current_exe().map_err(|e| format!("Failed to locate exe: {e}"))?;
    let cmd_val = format!("\"{}\" \"%1\"", exe.display());
    let mut keys = vec![r"HKCU\Software\Classes\Directory\shell\Krate".to_string()];
    for ext in [
        "mp3", "flac", "ogg", "opus", "m4a", "m4b", "mp4", "aac", "wav", "aiff", "wv", "ape", "mpc",
    ] {
        keys.push(format!(
            r"HKCU\Software\Classes\SystemFileAssociations\.{ext}\shell\Krate"
        ));
    }
    for key in keys {
        if enable {
            let st1 = Command::new("reg")
                .args(["add", &key, "/ve", "/t", "REG_SZ", "/d", "Open in Krate", "/f"])
                .status()
                .map_err(|e| format!("reg.exe failed: {e}"))?;
            if !st1.success() {
                return Err("Registry write failed.".to_string());
            }
            let cmd_key = format!(r"{key}\command");
            let _ = Command::new("reg")
                .args(["add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", &cmd_val, "/f"])
                .status();
        } else {
            let _ = Command::new("reg")
                .args(["delete", &key, "/f"])
                .status();
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn register_windows_explorer_menu(_enable: bool) -> Result<(), String> {
    Err("Explorer context menu integration is Windows-only.".to_string())
}


#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    pub paths: Vec<std::path::PathBuf>,
    pub append: bool,
    pub portable: bool,
}

pub fn parse_cli_args<I, S>(args: I) -> CliArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let mut out = CliArgs::default();
    let list: Vec<std::ffi::OsString> = args
        .into_iter()
        .map(|s| s.as_ref().to_os_string())
        .collect();
    let mut i = 0usize;
    while i < list.len() {
        let s = list[i].to_string_lossy();
        if s == "--portable" {
            out.portable = true;
        } else if s.eq_ignore_ascii_case("/add") || s == "--append" {
            out.append = true;
        } else if let Some(rest) = s
            .strip_prefix("/fp:")
            .or_else(|| s.strip_prefix("/FP:"))
            .or_else(|| s.strip_prefix("/fn:"))
            .or_else(|| s.strip_prefix("/FN:"))
        {
            let p = std::path::PathBuf::from(rest.trim_matches('"'));
            if p.exists() {
                out.paths.push(p);
            }
        } else if (s.eq_ignore_ascii_case("/fp")
            || s.eq_ignore_ascii_case("/fn")
            || s == "--folder"
            || s == "--file")
            && i + 1 < list.len()
        {
            i += 1;
            let p = std::path::PathBuf::from(&list[i]);
            if p.exists() {
                out.paths.push(p);
            }
        } else {
            let p = std::path::PathBuf::from(&list[i]);
            if p.exists() {
                out.paths.push(p);
            }
        }
        i += 1;
    }
    out
}

