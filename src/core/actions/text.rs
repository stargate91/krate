use encoding_rs::Encoding;

pub const SUPPORTED_CODEPAGES: &[&str] = &[
    "system-ansi",
    "windows-1250",
    "iso-8859-2",
    "windows-1251",
    "windows-1252",
    "iso-8859-1",
    "windows-1253",
    "windows-1254",
    "windows-1255",
    "windows-1256",
    "windows-1257",
    "windows-1258",
    "iso-8859-3",
    "iso-8859-4",
    "iso-8859-5",
    "iso-8859-6",
    "iso-8859-7",
    "iso-8859-8",
    "iso-8859-13",
    "iso-8859-15",
    "koi8-r",
    "koi8-u",
    "ibm866",
    "macintosh",
    "shift_jis",
    "euc-jp",
    "gbk",
    "big5",
    "euc-kr",
    "windows-874",
    "utf-8-double",
];

pub fn to_title_case_with_options(
    input: &str,
    custom_delims: &str,
    preserve_uppercase: bool,
) -> String {
    let mut out = String::with_capacity(input.len());
    let mut start_of_word = true;
    for ch in input.chars() {
        let is_delim = if custom_delims.is_empty() {
            !ch.is_alphanumeric() && !matches!(ch, '\'' | '’')
        } else {
            custom_delims.contains(ch)
        };
        if is_delim || !ch.is_alphanumeric() {
            out.push(ch);
            if is_delim {
                start_of_word = true;
            }
        } else if start_of_word || (preserve_uppercase && ch.is_uppercase()) {
            for up in ch.to_uppercase() {
                out.push(up);
            }
            start_of_word = false;
        } else {
            for low in ch.to_lowercase() {
                out.push(low);
            }
        }
    }
    out
}

pub fn to_title_case_with_delimiters(input: &str, custom_delims: &str) -> String {
    to_title_case_with_options(input, custom_delims, false)
}

pub fn to_title_case(input: &str) -> String {
    to_title_case_with_delimiters(input, "")
}

pub(super) fn resolve_codepage_encoding(codepage: &str) -> Result<&'static Encoding, String> {
    let cp_norm = codepage.trim().to_ascii_lowercase();
    if cp_norm == "utf-8-double" {
        return Ok(encoding_rs::UTF_8);
    }
    if cp_norm == "system-ansi" {
        let enc = match crate::core::platform::system_ansi_code_page() {
            Some(874) => encoding_rs::WINDOWS_874,
            Some(932) => encoding_rs::SHIFT_JIS,
            Some(936) => encoding_rs::GBK,
            Some(949) => encoding_rs::EUC_KR,
            Some(950) => encoding_rs::BIG5,
            Some(1250) => encoding_rs::WINDOWS_1250,
            Some(1251) => encoding_rs::WINDOWS_1251,
            Some(1252) => encoding_rs::WINDOWS_1252,
            Some(1253) => encoding_rs::WINDOWS_1253,
            Some(1254) => encoding_rs::WINDOWS_1254,
            Some(1255) => encoding_rs::WINDOWS_1255,
            Some(1256) => encoding_rs::WINDOWS_1256,
            Some(1257) => encoding_rs::WINDOWS_1257,
            Some(1258) => encoding_rs::WINDOWS_1258,
            Some(65001) => encoding_rs::UTF_8,
            other => {
                tracing::warn!(codepage = ?other, "Unmapped or unavailable system ANSI code page; falling back to WINDOWS_1252");
                encoding_rs::WINDOWS_1252
            }
        };
        return Ok(enc);
    }
    Encoding::for_label(cp_norm.as_bytes())
        .ok_or_else(|| format!("Unsupported codepage: {codepage}"))
}

pub fn convert_codepage_str(input: &str, codepage: &str) -> Result<String, String> {
    let enc = resolve_codepage_encoding(codepage)?;

    let mut raw_bytes = Vec::with_capacity(input.len());
    for ch in input.chars() {
        let code = ch as u32;
        if code <= 0xFF {
            raw_bytes.push(code as u8);
        } else {
            let mut s = [0u8; 4];
            let ch_str = ch.encode_utf8(&mut s);
            let (cp_bytes, _, had_unmapped) = encoding_rs::WINDOWS_1252.encode(ch_str);
            if !had_unmapped {
                raw_bytes.extend_from_slice(&cp_bytes);
            } else {
                tracing::warn!(char = %ch, codepage = %codepage, "Unmapped non-CP1252 character in codepage conversion; passing UTF-8 bytes");
                raw_bytes.extend_from_slice(ch_str.as_bytes());
            }
        }
    }
    let (decoded, _, had_errors) = enc.decode(&raw_bytes);
    if had_errors {
        tracing::warn!(codepage = %codepage, "Codepage decode encountered malformed byte sequences");
    }
    Ok(decoded.into_owned())
}

pub fn to_sentence_case_with_options(input: &str, first_only: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cap_next = true;
    for ch in input.chars() {
        if ch.is_alphabetic() {
            if cap_next {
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
            if !first_only && matches!(ch, '.' | '!' | '?') {
                cap_next = true;
            }
        }
    }
    out
}

pub fn to_sentence_case(input: &str) -> String {
    to_sentence_case_with_options(input, false)
}

pub fn trim_spaces(input: &str, collapse_inner: bool) -> String {
    let trimmed = input.trim();
    if !collapse_inner {
        return trimmed.to_string();
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_space = false;
    for ch in trimmed.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}
