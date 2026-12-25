use std::cmp::Ordering;

use regex::{Regex, RegexBuilder};

use crate::core::model::{FieldKey, Track};
use crate::core::pattern::format_track_template;
use crate::core::settings::ColumnId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortSpec {
    pub column: ColumnId,
    pub ascending: bool,
}

impl Default for SortSpec {
    fn default() -> Self {
        Self {
            column: ColumnId::FileName,
            ascending: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortColumnSpec {
    pub column_id: String,
    pub builtin: Option<ColumnId>,
    pub sort_pattern: Option<String>,
    pub numeric: bool,
    pub ascending: bool,
}

impl Default for SortColumnSpec {
    fn default() -> Self {
        Self {
            column_id: "builtin:FileName".to_string(),
            builtin: Some(ColumnId::FileName),
            sort_pattern: None,
            numeric: false,
            ascending: true,
        }
    }
}

/// Zero-allocation case-insensitive substring check.
/// Expects `needle_lower` to already be lowercased.
fn contains_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle_lower.as_bytes();
        if n.len() > h.len() {
            return false;
        }
        return h
            .windows(n.len())
            .any(|win| win.iter().zip(n).all(|(&a, &b)| a.to_ascii_lowercase() == b));
    }

    for (start_idx, _) in haystack.char_indices() {
        let mut h_lower = haystack[start_idx..].chars().flat_map(|c| c.to_lowercase());
        let mut n_chars = needle_lower.chars();
        let matched = loop {
            match n_chars.next() {
                None => break true,
                Some(nc) => match h_lower.next() {
                    Some(hc) if hc == nc => continue,
                    _ => break false,
                },
            }
        };
        if matched {
            return true;
        }
    }
    false
}

fn eq_ignore_case(a: &str, b_lower: &str) -> bool {
    if a.is_ascii() && b_lower.is_ascii() {
        return a.len() == b_lower.len() && a.eq_ignore_ascii_case(b_lower);
    }
    a.chars()
        .flat_map(|c| c.to_lowercase())
        .eq(b_lower.chars())
}

/// Zero-allocation case-insensitive ordering (ASCII fast-path).
fn cmp_ignore_case(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        for (&ca, &cb) in a.as_bytes().iter().zip(b.as_bytes().iter()) {
            let ord = ca.to_ascii_lowercase().cmp(&cb.to_ascii_lowercase());
            if ord != Ordering::Equal {
                return ord;
            }
        }
        return a.len().cmp(&b.len());
    }

    let mut ia = a.chars().flat_map(|c| c.to_lowercase());
    let mut ib = b.chars().flat_map(|c| c.to_lowercase());
    loop {
        match (ia.next(), ib.next()) {
            (Some(ca), Some(cb)) => {
                let ord = ca.cmp(&cb);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FilterField {
    AllFields,
    Tag(FieldKey),
    FileName,
    Extension,
    Directory,
    Bitrate,
    SampleRate,
    Duration,
    FileSize,
    TagTypes,
    Dirty,
    Cover,
    Dynamic(String),
    Script(String),
}

impl FilterField {
    fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.contains('$') {
            return Some(FilterField::Script(trimmed.to_string()));
        }
        let stripped = trimmed.trim_matches('%');
        let norm = stripped.to_ascii_lowercase();
        match norm.as_str() {
            "*" => Some(FilterField::AllFields),
            "title" => Some(FilterField::Tag(FieldKey::Title)),
            "artist" => Some(FilterField::Tag(FieldKey::Artist)),
            "album" => Some(FilterField::Tag(FieldKey::Album)),
            "albumartist" | "album_artist" => Some(FilterField::Tag(FieldKey::AlbumArtist)),
            "composer" => Some(FilterField::Tag(FieldKey::Composer)),
            "year" | "date" => Some(FilterField::Tag(FieldKey::Year)),
            "track" => Some(FilterField::Tag(FieldKey::Track)),
            "tracktotal" => Some(FilterField::Tag(FieldKey::TrackTotal)),
            "disc" => Some(FilterField::Tag(FieldKey::Disc)),
            "disctotal" => Some(FilterField::Tag(FieldKey::DiscTotal)),
            "genre" => Some(FilterField::Tag(FieldKey::Genre)),
            "comment" => Some(FilterField::Tag(FieldKey::Comment)),
            "file" | "filename" | "_filename" | "_filename_ext" => Some(FilterField::FileName),
            "ext" | "extension" | "_extension" | "format" => Some(FilterField::Extension),
            "dir" | "directory" | "_directory" => Some(FilterField::Directory),
            "bitrate" | "_bitrate" => Some(FilterField::Bitrate),
            "samplerate" | "_samplerate" => Some(FilterField::SampleRate),
            "duration" | "length" | "_length_seconds" => Some(FilterField::Duration),
            "size" | "_file_size" => Some(FilterField::FileSize),
            "tag" | "_tag" => Some(FilterField::TagTypes),
            "dirty" | "modified" => Some(FilterField::Dirty),
            "cover" | "covers" | "_covers" => Some(FilterField::Cover),
            _ => {
                if stripped
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                {
                    if trimmed.starts_with('%') && trimmed.ends_with('%') && trimmed.len() > 2 {
                        Some(FilterField::Script(trimmed.to_string()))
                    } else {
                        Some(FilterField::Dynamic(stripped.to_ascii_uppercase()))
                    }
                } else {
                    None
                }
            }
        }
    }

    fn eval_owned(&self, track: &Track) -> Option<String> {
        match self {
            FilterField::Dynamic(name) => Some(track.current_tags.get_extra_joined(name)),
            FilterField::Script(tpl) => Some(format_track_template(track, 1, 1, tpl, false)),
            _ => None,
        }
    }

    fn text_value<'a>(&self, track: &'a Track) -> Option<&'a str> {
        match self {
            FilterField::Tag(k) => Some(track.current_tags.get(*k)),
            FilterField::FileName => Some(&track.file_name),
            FilterField::Extension => track.path.extension().and_then(|e| e.to_str()),
            FilterField::Directory => track
                .path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str()),
            FilterField::TagTypes => Some(&track.tag_summary),
            FilterField::Dirty => Some(if track.is_dirty() { "true" } else { "false" }),
            FilterField::Cover => Some(if track.cover_edit.has_cover() {
                "yes"
            } else {
                "no"
            }),
            FilterField::AllFields
            | FilterField::Bitrate
            | FilterField::SampleRate
            | FilterField::Duration
            | FilterField::FileSize
            | FilterField::Dynamic(_)
            | FilterField::Script(_) => None,
        }
    }

    fn numeric_value(&self, track: &Track) -> Option<i64> {
        match self {
            FilterField::Bitrate => track.properties.bitrate_kbps.map(|v| v as i64),
            FilterField::SampleRate => track.properties.sample_rate_hz.map(|v| v as i64),
            FilterField::Duration => Some(track.properties.duration_secs as i64),
            FilterField::FileSize => Some(track.file_size_bytes as i64),
            FilterField::Cover => Some(track.cover_edit.cover_count() as i64),
            FilterField::Tag(k) => parse_leading_num(track.current_tags.get(*k)).map(|n| n as i64),
            FilterField::Dynamic(name) => {
                parse_leading_num(&track.current_tags.get_extra_joined(name)).map(|n| n as i64)
            }
            FilterField::Script(tpl) => {
                let s = format_track_template(track, 1, 1, tpl, false);
                s.trim().parse::<i64>().ok().or_else(|| parse_leading_num(&s).map(|n| n as i64))
            }
            _ => None,
        }
    }

    fn is_present(&self, track: &Track) -> bool {
        match self {
            FilterField::AllFields => {
                FieldKey::ALL
                    .iter()
                    .any(|&k| !track.current_tags.get(k).trim().is_empty())
                    || track
                        .current_tags
                        .extra
                        .values()
                        .any(|vals| vals.iter().any(|v| !v.trim().is_empty()))
            }
            FilterField::Cover => track.cover_edit.has_cover(),
            FilterField::Dirty => track.is_dirty(),
            FilterField::Bitrate => track.properties.bitrate_kbps.is_some(),
            FilterField::SampleRate => track.properties.sample_rate_hz.is_some(),
            FilterField::Duration => track.properties.duration_secs > 0,
            FilterField::FileSize => track.file_size_bytes > 0,
            FilterField::Dynamic(name) => !track.current_tags.get_extra_joined(name).trim().is_empty(),
            FilterField::Script(tpl) => !format_track_template(track, 1, 1, tpl, false).trim().is_empty(),
            _ => self
                .text_value(track)
                .is_some_and(|s| !s.trim().is_empty()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CmpOp {
    Greater,
    GreaterEq,
    Less,
    LessEq,
    Eq,
}

#[derive(Debug, Clone)]
enum FilterExpr {
    True,
    AnyText(String),
    Has { field: FilterField, needle_lower: String },
    Is { field: FilterField, exact_lower: String },
    Matches { field: FilterField, regex: Regex },
    Compare { field: FilterField, op: CmpOp, value: i64 },
    CompareText { field: FilterField, op: CmpOp, value: String },
    Present(FilterField),
    BoolField { field: FilterField, expected: bool },
    Not(Box<FilterExpr>),
    And(Box<FilterExpr>, Box<FilterExpr>),
    Or(Box<FilterExpr>, Box<FilterExpr>),
}

impl FilterExpr {
    fn eval(&self, track: &Track) -> bool {
        match self {
            FilterExpr::True => true,
            FilterExpr::AnyText(needle) => contains_any_field(track, needle),
            FilterExpr::Has {
                field,
                needle_lower,
            } => {
                if *field == FilterField::AllFields {
                    return contains_any_field(track, needle_lower);
                }
                if *field == FilterField::Dirty {
                    return match needle_lower.as_str() {
                        "true" | "1" | "yes" => track.is_dirty(),
                        "false" | "0" | "no" => !track.is_dirty(),
                        _ => true,
                    };
                }
                if *field == FilterField::Cover {
                    return match needle_lower.as_str() {
                        "yes" | "true" | "1" => track.cover_edit.has_cover(),
                        "no" | "false" | "0" => !track.cover_edit.has_cover(),
                        _ => track.cover_edit.cover_count().to_string().contains(needle_lower.as_str()),
                    };
                }
                if let Some(txt) = field.text_value(track) {
                    contains_ignore_case(txt, needle_lower)
                } else if let Some(owned) = field.eval_owned(track) {
                    contains_ignore_case(&owned, needle_lower)
                } else if let Some(num) = field.numeric_value(track) {
                    num.to_string().contains(needle_lower.as_str())
                } else {
                    false
                }
            }
            FilterExpr::Is { field, exact_lower } => {
                if *field == FilterField::AllFields {
                    return FieldKey::ALL
                        .iter()
                        .any(|&k| eq_ignore_case(track.current_tags.get(k), exact_lower))
                        || eq_ignore_case(&track.file_name, exact_lower)
                        || track.current_tags.extra.values().any(|vals| {
                            vals.iter().any(|v| eq_ignore_case(v, exact_lower))
                        });
                }
                if *field == FilterField::Dirty {
                    return match exact_lower.as_str() {
                        "true" | "1" | "yes" => track.is_dirty(),
                        "false" | "0" | "no" => !track.is_dirty(),
                        _ => false,
                    };
                }
                if *field == FilterField::Cover {
                    return match exact_lower.as_str() {
                        "yes" | "true" | "1" => track.cover_edit.has_cover(),
                        "no" | "false" | "0" => !track.cover_edit.has_cover(),
                        _ => exact_lower
                            .parse::<usize>()
                            .is_ok_and(|n| n == track.cover_edit.cover_count()),
                    };
                }
                if let Some(txt) = field.text_value(track) {
                    eq_ignore_case(txt, exact_lower)
                } else if let Some(owned) = field.eval_owned(track) {
                    eq_ignore_case(&owned, exact_lower)
                } else if let Some(num) = field.numeric_value(track) {
                    exact_lower.parse::<i64>().is_ok_and(|v| v == num)
                } else {
                    false
                }
            }
            FilterExpr::Matches { field, regex } => {
                if *field == FilterField::AllFields {
                    return regex.is_match(&track.file_name)
                        || FieldKey::ALL
                            .iter()
                            .any(|&k| regex.is_match(track.current_tags.get(k)))
                        || track
                            .current_tags
                            .extra
                            .values()
                            .any(|vals| vals.iter().any(|v| regex.is_match(v)));
                }
                if let Some(txt) = field.text_value(track) {
                    regex.is_match(txt)
                } else if let Some(owned) = field.eval_owned(track) {
                    regex.is_match(&owned)
                } else if let Some(num) = field.numeric_value(track) {
                    regex.is_match(&num.to_string())
                } else {
                    false
                }
            }
            FilterExpr::Compare { field, op, value } => {
                let Some(num) = field.numeric_value(track) else {
                    return false;
                };
                match op {
                    CmpOp::Greater => num > *value,
                    CmpOp::GreaterEq => num >= *value,
                    CmpOp::Less => num < *value,
                    CmpOp::LessEq => num <= *value,
                    CmpOp::Eq => num == *value,
                }
            }
            FilterExpr::CompareText { field, op, value } => {
                let owned_val;
                let txt = if let Some(t) = field.text_value(track) {
                    t
                } else if let Some(o) = field.eval_owned(track) {
                    owned_val = o;
                    &owned_val
                } else {
                    return false;
                };
                let ord = cmp_ignore_case(txt, value);
                match op {
                    CmpOp::Greater => ord == Ordering::Greater,
                    CmpOp::GreaterEq => ord != Ordering::Less,
                    CmpOp::Less => ord == Ordering::Less,
                    CmpOp::LessEq => ord != Ordering::Greater,
                    CmpOp::Eq => ord == Ordering::Equal,
                }
            }
            FilterExpr::Present(field) => field.is_present(track),
            FilterExpr::BoolField { field, expected } => field.is_present(track) == *expected,
            FilterExpr::Not(inner) => !inner.eval(track),
            FilterExpr::And(a, b) => a.eval(track) && b.eval(track),
            FilterExpr::Or(a, b) => a.eval(track) || b.eval(track),
        }
    }
}

#[derive(Debug, Clone)]
enum Tok {
    LParen,
    RParen,
    And,
    Or,
    Not,
    Word(String),
}

fn tokenize_query(input: &str) -> Vec<Tok> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();

    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '(' {
            chars.next();
            tokens.push(Tok::LParen);
            continue;
        }
        if ch == ')' {
            chars.next();
            tokens.push(Tok::RParen);
            continue;
        }
        if ch == '"' || ch == '\'' {
            let quote = ch;
            chars.next();
            let mut buf = String::new();
            for c in chars.by_ref() {
                if c == quote {
                    break;
                }
                buf.push(c);
            }
            tokens.push(Tok::Word(buf));
            continue;
        }

        let mut buf = String::new();
        let mut fn_paren_depth = 0usize;
        while let Some(&c) = chars.peek() {
            if fn_paren_depth == 0
                && (c.is_whitespace() || c == ')' || (c == '(' && !buf.contains('$')))
            {
                break;
            }
            if c == '"' || c == '\'' {
                let q = c;
                chars.next();
                for qc in chars.by_ref() {
                    if qc == q {
                        break;
                    }
                    buf.push(qc);
                }
            } else {
                if c == '(' && buf.contains('$') {
                    fn_paren_depth += 1;
                } else if c == ')' && fn_paren_depth > 0 {
                    fn_paren_depth -= 1;
                }
                buf.push(c);
                chars.next();
            }
        }
        match buf.as_str() {
            "AND" => tokens.push(Tok::And),
            "OR" => tokens.push(Tok::Or),
            "NOT" => tokens.push(Tok::Not),
            _ => tokens.push(Tok::Word(buf)),
        }
    }

    tokens
}

struct Parser<'a> {
    tokens: &'a [Tok],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&'a Tok> {
        let tok = self.tokens.get(self.pos);
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn parse_or(&mut self) -> FilterExpr {
        let mut left = self.parse_and();
        while matches!(self.peek(), Some(Tok::Or)) {
            self.next();
            let right = self.parse_and();
            left = FilterExpr::Or(Box::new(left), Box::new(right));
        }
        left
    }

    fn parse_and(&mut self) -> FilterExpr {
        let mut left = self.parse_not();
        loop {
            match self.peek() {
                Some(Tok::And) => {
                    self.next();
                    let right = self.parse_not();
                    left = FilterExpr::And(Box::new(left), Box::new(right));
                }
                Some(Tok::Not | Tok::LParen | Tok::Word(_)) => {
                    let right = self.parse_not();
                    left = FilterExpr::And(Box::new(left), Box::new(right));
                }
                _ => break,
            }
        }
        left
    }

    fn parse_not(&mut self) -> FilterExpr {
        if matches!(self.peek(), Some(Tok::Not)) {
            self.next();
            return FilterExpr::Not(Box::new(self.parse_not()));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> FilterExpr {
        match self.next() {
            Some(Tok::LParen) => {
                let expr = self.parse_or();
                if matches!(self.peek(), Some(Tok::RParen)) {
                    self.next();
                }
                expr
            }
            Some(Tok::Word(word)) => self.parse_predicate(word),
            _ => FilterExpr::True,
        }
    }

    fn parse_predicate(&mut self, first: &str) -> FilterExpr {
        // Mp3tag prefix syntax: `PRESENT <field>` / `MISSING <field>`
        if first == "PRESENT"
            && let Some(Tok::Word(field_word)) = self.peek()
            && let Some(field) = FilterField::parse(field_word)
        {
            self.next();
            return FilterExpr::Present(field);
        }
        if first == "MISSING"
            && let Some(Tok::Word(field_word)) = self.peek()
            && let Some(field) = FilterField::parse(field_word)
        {
            self.next();
            return FilterExpr::Not(Box::new(FilterExpr::Present(field)));
        }

        // Check Mp3tag binary/unary keyword operators: `<field> IS|HAS|MATCHES|GREATER|LESS|EQUAL|PRESENT|MISSING`
        if let Some(field) = FilterField::parse(first)
            && let Some(Tok::Word(op_word)) = self.peek()
        {
            match op_word.as_str() {
                "PRESENT" => {
                    self.next();
                    return FilterExpr::Present(field);
                }
                "MISSING" => {
                    self.next();
                    return FilterExpr::Not(Box::new(FilterExpr::Present(field)));
                }
                "IS" => {
                    self.next();
                    if let Some(Tok::Word(val)) = self.next() {
                        return FilterExpr::Is {
                            field,
                            exact_lower: val.to_lowercase(),
                        };
                    }
                    return FilterExpr::True;
                }
                "HAS" => {
                    self.next();
                    if let Some(Tok::Word(val)) = self.next() {
                        return FilterExpr::Has {
                            field,
                            needle_lower: val.to_lowercase(),
                        };
                    }
                    return FilterExpr::True;
                }
                "MATCHES" => {
                    self.next();
                    if let Some(Tok::Word(pat)) = self.next() {
                        if let Ok(regex) = RegexBuilder::new(pat).case_insensitive(true).build() {
                            return FilterExpr::Matches { field, regex };
                        }
                        return FilterExpr::Not(Box::new(FilterExpr::True));
                    }
                    return FilterExpr::True;
                }
                "EQUAL" => {
                    self.next();
                    if let Some(Tok::Word(val)) = self.next() {
                        if let Ok(n) = val.trim().parse::<i64>() {
                            return FilterExpr::Compare {
                                field,
                                op: CmpOp::Eq,
                                value: n,
                            };
                        }
                        return FilterExpr::Is {
                            field,
                            exact_lower: val.to_lowercase(),
                        };
                    }
                    return FilterExpr::True;
                }
                "GREATER" => {
                    self.next();
                    if let Some(Tok::Word(val)) = self.next() {
                        if let Ok(n) = val.trim().parse::<i64>() {
                            return FilterExpr::Compare {
                                field,
                                op: CmpOp::Greater,
                                value: n,
                            };
                        }
                        return FilterExpr::CompareText {
                            field,
                            op: CmpOp::Greater,
                            value: val.clone(),
                        };
                    }
                    return FilterExpr::True;
                }
                "LESS" => {
                    self.next();
                    if let Some(Tok::Word(val)) = self.next() {
                        if let Ok(n) = val.trim().parse::<i64>() {
                            return FilterExpr::Compare {
                                field,
                                op: CmpOp::Less,
                                value: n,
                            };
                        }
                        return FilterExpr::CompareText {
                            field,
                            op: CmpOp::Less,
                            value: val.clone(),
                        };
                    }
                    return FilterExpr::True;
                }
                ">=" | "<=" | ">" | "<" | "=" => {
                    let cmp = match op_word.as_str() {
                        ">=" => CmpOp::GreaterEq,
                        "<=" => CmpOp::LessEq,
                        ">" => CmpOp::Greater,
                        "<" => CmpOp::Less,
                        _ => CmpOp::Eq,
                    };
                    self.next();
                    if let Some(Tok::Word(val)) = self.next()
                        && let Ok(n) = val.trim().parse::<i64>()
                    {
                        return FilterExpr::Compare {
                            field,
                            op: cmp,
                            value: n,
                        };
                    }
                    return FilterExpr::True;
                }
                _ => {}
            }
        }

        // Shorthand numeric comparison: `year>1990`, `bitrate<=192`, `duration>=300`
        for (op_str, op) in [
            (">=", CmpOp::GreaterEq),
            ("<=", CmpOp::LessEq),
            (">", CmpOp::Greater),
            ("<", CmpOp::Less),
            ("=", CmpOp::Eq),
        ] {
            if let Some((lhs, rhs)) = first.split_once(op_str)
                && let Some(field) = FilterField::parse(lhs)
                && let Ok(num) = rhs.trim().parse::<i64>()
            {
                return FilterExpr::Compare {
                    field,
                    op,
                    value: num,
                };
            }
        }

        // Prefix:value syntax (`artist:queen`, `ext:flac`, `modified:true`, `cover:yes`)
        if let Some((prefix, value)) = first.split_once(':')
            && let Some(field) = FilterField::parse(prefix)
        {
            let val_lower = value.to_lowercase();
            if (field == FilterField::Dirty || field == FilterField::Cover)
                && let Some(expected) = parse_bool_word(&val_lower)
            {
                return FilterExpr::BoolField { field, expected };
            }
            return FilterExpr::Has {
                field,
                needle_lower: val_lower,
            };
        }

        FilterExpr::AnyText(first.to_lowercase())
    }
}

fn parse_bool_word(s: &str) -> Option<bool> {
    match s {
        "true" | "1" | "yes" | "igen" => Some(true),
        "false" | "0" | "no" | "nem" => Some(false),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct CompiledFilter {
    expr: FilterExpr,
}

impl CompiledFilter {
    pub fn parse(query: &str) -> Self {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Self {
                expr: FilterExpr::True,
            };
        }
        let tokens = tokenize_query(trimmed);
        if tokens.is_empty() {
            return Self {
                expr: FilterExpr::True,
            };
        }
        let mut parser = Parser {
            tokens: &tokens,
            pos: 0,
        };
        Self {
            expr: parser.parse_or(),
        }
    }

    pub fn matches(&self, track: &Track, only_dirty: bool) -> bool {
        if only_dirty && !track.is_dirty() {
            return false;
        }
        self.expr.eval(track)
    }
}

pub fn matches_filter(track: &Track, query: &str, only_dirty: bool) -> bool {
    CompiledFilter::parse(query).matches(track, only_dirty)
}

fn contains_any_field(track: &Track, needle_lower: &str) -> bool {
    let t = &track.current_tags;
    contains_ignore_case(&track.file_name, needle_lower)
        || contains_ignore_case(&t.title, needle_lower)
        || contains_ignore_case(&t.artist, needle_lower)
        || contains_ignore_case(&t.album, needle_lower)
        || contains_ignore_case(&t.album_artist, needle_lower)
        || contains_ignore_case(&t.composer, needle_lower)
        || contains_ignore_case(&t.genre, needle_lower)
        || contains_ignore_case(&t.year, needle_lower)
        || contains_ignore_case(&t.comment, needle_lower)
        || t.extra
            .values()
            .any(|vals| vals.iter().any(|v| contains_ignore_case(v, needle_lower)))
}

fn parse_leading_num(s: &str) -> Option<u32> {
    let mut num: u32 = 0;
    let mut found = false;
    for b in s.trim().bytes() {
        if b.is_ascii_digit() {
            found = true;
            num = num.saturating_mul(10).saturating_add((b - b'0') as u32);
        } else {
            break;
        }
    }
    found.then_some(num)
}

fn compare_builtin_column(a: &Track, b: &Track, column: ColumnId) -> Ordering {
    compare_builtin_column_opts(a, b, column, false)
}

fn compare_builtin_column_opts(
    a: &Track,
    b: &Track,
    column: ColumnId,
    natural_sort: bool,
) -> Ordering {
    let cmp_str = |x: &str, y: &str| {
        if natural_sort {
            crate::core::export::cmp_natural_ci(x, y)
        } else {
            cmp_ignore_case(x, y)
        }
    };
    match column {
        ColumnId::Dirty => a.is_dirty().cmp(&b.is_dirty()),
        ColumnId::FileName => cmp_str(&a.file_name, &b.file_name),
        ColumnId::Title => cmp_str(&a.current_tags.title, &b.current_tags.title),
        ColumnId::Artist => cmp_str(&a.current_tags.artist, &b.current_tags.artist),
        ColumnId::Album => cmp_str(&a.current_tags.album, &b.current_tags.album),
        ColumnId::AlbumArtist => {
            cmp_str(&a.current_tags.album_artist, &b.current_tags.album_artist)
        }
        ColumnId::Composer => {
            cmp_str(&a.current_tags.composer, &b.current_tags.composer)
        }
        ColumnId::Year => a.current_tags.year.cmp(&b.current_tags.year),
        ColumnId::Track => {
            let na = parse_leading_num(&a.current_tags.track);
            let nb = parse_leading_num(&b.current_tags.track);
            match (na, nb) {
                (Some(x), Some(y)) => x.cmp(&y),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => a.current_tags.track.cmp(&b.current_tags.track),
            }
        }
        ColumnId::Genre => cmp_str(&a.current_tags.genre, &b.current_tags.genre),
        ColumnId::Duration => a.properties.duration_secs.cmp(&b.properties.duration_secs),
        ColumnId::Bitrate => a.properties.bitrate_kbps.cmp(&b.properties.bitrate_kbps),
        ColumnId::Format => a.properties.format_name.cmp(&b.properties.format_name),
        ColumnId::TagTypes => a.tag_summary.cmp(&b.tag_summary),
    }
}

pub fn compare_tracks(a: &Track, b: &Track, sort: SortSpec) -> Ordering {
    let ord = compare_builtin_column(a, b, sort.column);
    let ord = if ord == Ordering::Equal {
        cmp_ignore_case(&a.file_name, &b.file_name)
    } else {
        ord
    };
    if sort.ascending { ord } else { ord.reverse() }
}

pub fn compare_tracks_multi(
    a: &Track,
    b: &Track,
    sort_stack: &[SortColumnSpec],
    column_defs: &[crate::core::settings::ColumnDef],
) -> Ordering {
    compare_tracks_multi_with_options(a, b, sort_stack, column_defs, false)
}

pub fn compare_tracks_multi_with_options(
    a: &Track,
    b: &Track,
    sort_stack: &[SortColumnSpec],
    column_defs: &[crate::core::settings::ColumnDef],
    natural_sort: bool,
) -> Ordering {
    for spec in sort_stack {
        let ord = if let Some(col_id) = spec.builtin
            && spec.sort_pattern.is_none()
        {
            compare_builtin_column_opts(a, b, col_id, natural_sort)
        } else {
            let pat = spec.sort_pattern.as_deref().unwrap_or_else(|| {
                column_defs
                    .iter()
                    .find(|c| c.id == spec.column_id)
                    .map(|c| c.value_pattern.as_str())
                    .unwrap_or("")
            });
            let va = format_track_template(a, 1, 1, pat, false);
            let vb = format_track_template(b, 1, 1, pat, false);
            if spec.numeric {
                match (parse_leading_num(&va), parse_leading_num(&vb)) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => {
                        if natural_sort {
                            crate::core::export::cmp_natural_ci(&va, &vb)
                        } else {
                            cmp_ignore_case(&va, &vb)
                        }
                    }
                }
            } else if natural_sort {
                crate::core::export::cmp_natural_ci(&va, &vb)
            } else {
                cmp_ignore_case(&va, &vb)
            }
        };
        if ord != Ordering::Equal {
            return if spec.ascending { ord } else { ord.reverse() };
        }
    }
    if natural_sort {
        crate::core::export::cmp_natural_ci(&a.file_name, &b.file_name)
    } else {
        cmp_ignore_case(&a.file_name, &b.file_name)
    }
}
