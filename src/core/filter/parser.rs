use regex::RegexBuilder;

use crate::core::model::FieldKey;

use super::{CmpOp, FilterExpr, FilterField};

impl FilterField {
    pub(super) fn parse(raw: &str) -> Option<Self> {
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
            "track" | "tracknumber" => Some(FilterField::Tag(FieldKey::Track)),
            "tracktotal" | "totaltracks" => Some(FilterField::Tag(FieldKey::TrackTotal)),
            "disc" | "discnumber" => Some(FilterField::Tag(FieldKey::Disc)),
            "disctotal" | "totaldiscs" => Some(FilterField::Tag(FieldKey::DiscTotal)),
            "genre" => Some(FilterField::Tag(FieldKey::Genre)),
            "comment" => Some(FilterField::Tag(FieldKey::Comment)),
            "file" | "filename" | "_filename" | "_filename_ext" => Some(FilterField::FileName),
            "ext" | "extension" | "_extension" | "format" => Some(FilterField::Extension),
            "dir" | "directory" | "_directory" => Some(FilterField::Directory),
            "bitrate" | "_bitrate" => Some(FilterField::Bitrate),
            "samplerate" | "_samplerate" => Some(FilterField::SampleRate),
            "duration" | "length" | "_length_seconds" => Some(FilterField::Duration),
            "size" | "_file_size" | "_file_size_bytes" => Some(FilterField::FileSize),
            "_file_size_kb" => Some(FilterField::FileSizeKb),
            "_file_size_mb" => Some(FilterField::FileSizeMb),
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
        if (first == "MISSING" || first == "ABSENT")
            && let Some(Tok::Word(field_word)) = self.peek()
            && let Some(field) = FilterField::parse(field_word)
        {
            self.next();
            return FilterExpr::Not(Box::new(FilterExpr::Present(field)));
        }

        // Check Mp3tag binary/unary keyword operators: `<field> IS|HAS|MATCHES|GREATER|LESS|EQUAL|PRESENT|MISSING|ABSENT`
        if let Some(field) = FilterField::parse(first)
            && let Some(Tok::Word(op_word)) = self.peek()
        {
            match op_word.as_str() {
                "PRESENT" => {
                    self.next();
                    return FilterExpr::Present(field);
                }
                "MISSING" | "ABSENT" => {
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
                    return FilterExpr::Not(Box::new(FilterExpr::True));
                }
                "HAS" => {
                    self.next();
                    if let Some(Tok::Word(val)) = self.next() {
                        return FilterExpr::Has {
                            field,
                            needle_lower: val.to_lowercase(),
                        };
                    }
                    return FilterExpr::Not(Box::new(FilterExpr::True));
                }
                "MATCHES" => {
                    self.next();
                    if let Some(Tok::Word(pat)) = self.next() {
                        match RegexBuilder::new(pat).case_insensitive(true).build() {
                            Ok(regex) => return FilterExpr::Matches { field, regex },
                            Err(e) => {
                                tracing::warn!(pattern = %pat, error = %e, "Invalid MATCHES filter regex");
                                return FilterExpr::Not(Box::new(FilterExpr::True));
                            }
                        }
                    }
                    tracing::warn!("MATCHES filter operator missing pattern operand");
                    return FilterExpr::Not(Box::new(FilterExpr::True));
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
                    return FilterExpr::Not(Box::new(FilterExpr::True));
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
                    return FilterExpr::Not(Box::new(FilterExpr::True));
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
                    return FilterExpr::Not(Box::new(FilterExpr::True));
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
                    return FilterExpr::Not(Box::new(FilterExpr::True));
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
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

pub(super) fn parse_query(query: &str) -> FilterExpr {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return FilterExpr::True;
    }
    let tokens = tokenize_query(trimmed);
    if tokens.is_empty() {
        return FilterExpr::True;
    }
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
    };
    parser.parse_or()
}

