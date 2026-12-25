use std::ffi::OsStr;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CliArgs {
    pub paths: Vec<PathBuf>,
    pub append: bool,
    pub portable: bool,
}

pub fn parse_cli_args<I, S>(args: I) -> CliArgs
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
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
            let p = PathBuf::from(rest.trim_matches('"'));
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
            let p = PathBuf::from(&list[i]);
            if p.exists() {
                out.paths.push(p);
            }
        } else {
            let p = PathBuf::from(&list[i]);
            if p.exists() {
                out.paths.push(p);
            }
        }
        i += 1;
    }
    out
}

/// Splits a command-line template string into arguments, preserving quoted substrings.
pub fn split_command_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token {
                    args.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            c => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        args.push(cur);
    }
    args
}

