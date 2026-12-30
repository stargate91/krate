mod eval;
mod parser;

use regex::Regex;

use crate::core::model::{FieldKey, Track};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum FilterField {
    AllFields,
    Tag(FieldKey),
    FileName,
    Extension,
    Directory,
    Bitrate,
    SampleRate,
    Duration,
    FileSize,
    FileSizeKb,
    FileSizeMb,
    TagTypes,
    Dirty,
    Cover,
    Dynamic(String),
    Script(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CmpOp {
    Greater,
    GreaterEq,
    Less,
    LessEq,
    Eq,
}

#[derive(Debug, Clone)]
pub(super) enum FilterExpr {
    True,
    AnyText(String),
    Has {
        field: FilterField,
        needle_lower: String,
    },
    Is {
        field: FilterField,
        exact_lower: String,
    },
    Matches {
        field: FilterField,
        regex: Regex,
    },
    Compare {
        field: FilterField,
        op: CmpOp,
        value: i64,
    },
    CompareText {
        field: FilterField,
        op: CmpOp,
        value: String,
    },
    Present(FilterField),
    BoolField {
        field: FilterField,
        expected: bool,
    },
    Not(Box<FilterExpr>),
    And(Box<FilterExpr>, Box<FilterExpr>),
    Or(Box<FilterExpr>, Box<FilterExpr>),
}

#[derive(Debug, Clone)]
pub struct CompiledFilter {
    expr: FilterExpr,
}

impl CompiledFilter {
    pub fn parse(query: &str) -> Self {
        Self {
            expr: parser::parse_query(query),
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

