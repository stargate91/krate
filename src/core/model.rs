use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use lofty::picture::PictureType;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FieldKey {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Composer,
    Year,
    Track,
    TrackTotal,
    Disc,
    DiscTotal,
    Genre,
    Comment,
}

impl FieldKey {
    pub const ALL: [FieldKey; 12] = [
        FieldKey::Title,
        FieldKey::Artist,
        FieldKey::Album,
        FieldKey::AlbumArtist,
        FieldKey::Composer,
        FieldKey::Year,
        FieldKey::Track,
        FieldKey::TrackTotal,
        FieldKey::Disc,
        FieldKey::DiscTotal,
        FieldKey::Genre,
        FieldKey::Comment,
    ];

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().trim_matches('%').to_ascii_uppercase().as_str() {
            "TITLE" => Some(FieldKey::Title),
            "ARTIST" => Some(FieldKey::Artist),
            "ALBUM" => Some(FieldKey::Album),
            "ALBUMARTIST" | "ALBUM_ARTIST" | "ALBUM ARTIST" => Some(FieldKey::AlbumArtist),
            "COMPOSER" => Some(FieldKey::Composer),
            "YEAR" | "DATE" => Some(FieldKey::Year),
            "TRACK" | "TRACKNUMBER" => Some(FieldKey::Track),
            "TRACKTOTAL" | "TOTALTRACKS" => Some(FieldKey::TrackTotal),
            "DISC" | "DISCNUMBER" => Some(FieldKey::Disc),
            "DISCTOTAL" | "TOTALDISCS" => Some(FieldKey::DiscTotal),
            "GENRE" => Some(FieldKey::Genre),
            "COMMENT" => Some(FieldKey::Comment),
            _ => None,
        }
    }

    pub fn canonical_name(self) -> &'static str {
        match self {
            FieldKey::Title => "TITLE",
            FieldKey::Artist => "ARTIST",
            FieldKey::Album => "ALBUM",
            FieldKey::AlbumArtist => "ALBUMARTIST",
            FieldKey::Composer => "COMPOSER",
            FieldKey::Year => "YEAR",
            FieldKey::Track => "TRACK",
            FieldKey::TrackTotal => "TRACKTOTAL",
            FieldKey::Disc => "DISC",
            FieldKey::DiscTotal => "DISCTOTAL",
            FieldKey::Genre => "GENRE",
            FieldKey::Comment => "COMMENT",
        }
    }

    pub fn upper_name(self) -> &'static str {
        match self {
            FieldKey::Title => "TITLE",
            FieldKey::Artist => "ARTIST",
            FieldKey::Album => "ALBUM",
            FieldKey::AlbumArtist => "ALBUMARTIST",
            FieldKey::Composer => "COMPOSER",
            FieldKey::Year => "YEAR",
            FieldKey::Track => "TRACK",
            FieldKey::TrackTotal => "TRACKTOTAL",
            FieldKey::Disc => "DISC",
            FieldKey::DiscTotal => "DISCTOTAL",
            FieldKey::Genre => "GENRE",
            FieldKey::Comment => "COMMENT",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FieldKey::Title => "Title",
            FieldKey::Artist => "Artist",
            FieldKey::Album => "Album",
            FieldKey::AlbumArtist => "Album Artist",
            FieldKey::Composer => "Composer",
            FieldKey::Year => "Year / Date",
            FieldKey::Track => "Track",
            FieldKey::TrackTotal => "Track Total",
            FieldKey::Disc => "Disc",
            FieldKey::DiscTotal => "Disc Total",
            FieldKey::Genre => "Genre",
            FieldKey::Comment => "Comment",
        }
    }

    pub fn placeholder_token(self) -> &'static str {
        match self {
            FieldKey::Title => "%title%",
            FieldKey::Artist => "%artist%",
            FieldKey::Album => "%album%",
            FieldKey::AlbumArtist => "%albumartist%",
            FieldKey::Composer => "%composer%",
            FieldKey::Year => "%year%",
            FieldKey::Track => "%track%",
            FieldKey::TrackTotal => "%tracktotal%",
            FieldKey::Disc => "%disc%",
            FieldKey::DiscTotal => "%disctotal%",
            FieldKey::Genre => "%genre%",
            FieldKey::Comment => "%comment%",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CoverKind {
    #[default]
    Front,
    Back,
    Leaflet,
    Media,
    LeadArtist,
    Artist,
    Conductor,
    Band,
    Composer,
    Lyricist,
    Illustration,
    Other,
}

impl CoverKind {
    pub const ALL: [CoverKind; 12] = [
        CoverKind::Front,
        CoverKind::Back,
        CoverKind::Media,
        CoverKind::Leaflet,
        CoverKind::Artist,
        CoverKind::LeadArtist,
        CoverKind::Band,
        CoverKind::Conductor,
        CoverKind::Composer,
        CoverKind::Lyricist,
        CoverKind::Illustration,
        CoverKind::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CoverKind::Front => "Front Cover",
            CoverKind::Back => "Back Cover",
            CoverKind::Leaflet => "Leaflet",
            CoverKind::Media => "Media / Disc",
            CoverKind::LeadArtist => "Lead Artist",
            CoverKind::Artist => "Artist",
            CoverKind::Conductor => "Conductor",
            CoverKind::Band => "Band / Orchestra",
            CoverKind::Composer => "Composer",
            CoverKind::Lyricist => "Lyricist",
            CoverKind::Illustration => "Illustration",
            CoverKind::Other => "Other",
        }
    }

    pub fn from_label(label: &str) -> Self {
        Self::ALL
            .iter()
            .copied()
            .find(|k| k.label().eq_ignore_ascii_case(label.trim()))
            .unwrap_or(CoverKind::Other)
    }

    pub fn to_lofty(self) -> PictureType {
        match self {
            CoverKind::Front => PictureType::CoverFront,
            CoverKind::Back => PictureType::CoverBack,
            CoverKind::Leaflet => PictureType::Leaflet,
            CoverKind::Media => PictureType::Media,
            CoverKind::LeadArtist => PictureType::LeadArtist,
            CoverKind::Artist => PictureType::Artist,
            CoverKind::Conductor => PictureType::Conductor,
            CoverKind::Band => PictureType::Band,
            CoverKind::Composer => PictureType::Composer,
            CoverKind::Lyricist => PictureType::Lyricist,
            CoverKind::Illustration => PictureType::Illustration,
            CoverKind::Other => PictureType::Other,
        }
    }

    pub fn from_lofty(pt: PictureType) -> Self {
        match pt {
            PictureType::CoverFront => CoverKind::Front,
            PictureType::CoverBack => CoverKind::Back,
            PictureType::Leaflet => CoverKind::Leaflet,
            PictureType::Media => CoverKind::Media,
            PictureType::LeadArtist => CoverKind::LeadArtist,
            PictureType::Artist => CoverKind::Artist,
            PictureType::Conductor => CoverKind::Conductor,
            PictureType::Band => CoverKind::Band,
            PictureType::Composer => CoverKind::Composer,
            PictureType::Lyricist => CoverKind::Lyricist,
            PictureType::Illustration => CoverKind::Illustration,
            _ => CoverKind::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverArt {
    pub pic_type: CoverKind,
    pub mime_type: String,
    pub description: String,
    pub data: Arc<Vec<u8>>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl CoverArt {
    pub fn from_bytes(mime_type: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self::from_bytes_typed(CoverKind::Front, mime_type, bytes)
    }

    pub fn from_bytes_typed(
        pic_type: CoverKind,
        mime_type: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Self {
        Self::from_bytes_full(pic_type, mime_type, String::new(), bytes)
    }

    pub fn from_bytes_full(
        pic_type: CoverKind,
        mime_type: impl Into<String>,
        description: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Self {
        let dims = image::load_from_memory(&bytes)
            .ok()
            .map(|img| (img.width(), img.height()));
        Self {
            pic_type,
            mime_type: mime_type.into(),
            description: description.into(),
            data: Arc::new(bytes),
            width: dims.map(|d| d.0),
            height: dims.map(|d| d.1),
        }
    }

    pub fn size_kb(&self) -> usize {
        self.data.len() / 1024
    }
}

/// Memory-efficient cover state so scanning 50,000 tracks does not retain 50,000 cover buffers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverEdit {
    /// Covers on disk are untouched.
    Unchanged { cover_count: usize },
    /// Covers were explicitly replaced, added, or removed and await save.
    Modified(Vec<CoverArt>),
}

impl CoverEdit {
    pub fn unchanged(has_cover: bool) -> Self {
        Self::Unchanged {
            cover_count: usize::from(has_cover),
        }
    }

    pub fn is_dirty(&self) -> bool {
        matches!(self, CoverEdit::Modified(_))
    }

    pub fn has_cover(&self) -> bool {
        self.cover_count() > 0
    }

    pub fn cover_count(&self) -> usize {
        match self {
            CoverEdit::Unchanged { cover_count } => *cover_count,
            CoverEdit::Modified(list) => list.len(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagData {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub composer: String,
    pub year: String,
    pub track: String,
    pub track_total: String,
    pub disc: String,
    pub disc_total: String,
    pub genre: String,
    pub comment: String,
    /// Extended / multi-value metadata fields keyed by canonical uppercase name (e.g. "BPM", "ISRC", "LYRICS").
    pub extra: BTreeMap<String, Vec<String>>,
}

impl TagData {
    pub fn get(&self, key: FieldKey) -> &str {
        match key {
            FieldKey::Title => &self.title,
            FieldKey::Artist => &self.artist,
            FieldKey::Album => &self.album,
            FieldKey::AlbumArtist => &self.album_artist,
            FieldKey::Composer => &self.composer,
            FieldKey::Year => &self.year,
            FieldKey::Track => &self.track,
            FieldKey::TrackTotal => &self.track_total,
            FieldKey::Disc => &self.disc,
            FieldKey::DiscTotal => &self.disc_total,
            FieldKey::Genre => &self.genre,
            FieldKey::Comment => &self.comment,
        }
    }

    pub fn set(&mut self, key: FieldKey, value: String) {
        match key {
            FieldKey::Title => self.title = value,
            FieldKey::Artist => self.artist = value,
            FieldKey::Album => self.album = value,
            FieldKey::AlbumArtist => self.album_artist = value,
            FieldKey::Composer => self.composer = value,
            FieldKey::Year => self.year = value,
            FieldKey::Track => self.track = value,
            FieldKey::TrackTotal => self.track_total = value,
            FieldKey::Disc => self.disc = value,
            FieldKey::DiscTotal => self.disc_total = value,
            FieldKey::Genre => self.genre = value,
            FieldKey::Comment => self.comment = value,
        }
    }

    pub fn get_extra(&self, name: &str) -> &[String] {
        let key = name.trim().to_ascii_uppercase();
        self.extra.get(&key).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn get_extra_joined(&self, name: &str) -> String {
        self.get_extra(name).join(r"\\")
    }

    pub fn set_extra_values(&mut self, name: &str, values: Vec<String>) {
        let key = name.trim().to_ascii_uppercase();
        if key.is_empty() {
            return;
        }
        let cleaned: Vec<String> = values
            .into_iter()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        if cleaned.is_empty() {
            self.extra.remove(&key);
        } else {
            self.extra.insert(key, cleaned);
        }
    }

    pub fn set_extra_joined(&mut self, name: &str, joined: &str) {
        let parts: Vec<String> = joined.split(r"\\").map(|s| s.to_string()).collect();
        self.set_extra_values(name, parts);
    }

    pub fn get_any(&self, name: &str) -> String {
        if let Some(fk) = FieldKey::from_name(name) {
            self.get(fk).to_string()
        } else {
            self.get_extra_joined(name)
        }
    }

    pub fn get_any_values(&self, name: &str) -> Vec<String> {
        if let Some(fk) = FieldKey::from_name(name) {
            let v = self.get(fk);
            if v.is_empty() {
                Vec::new()
            } else {
                v.split(r"\\").map(|s| s.to_string()).collect()
            }
        } else {
            self.get_extra(name).to_vec()
        }
    }

    pub fn set_any(&mut self, name: &str, value: String) {
        if let Some(fk) = FieldKey::from_name(name) {
            self.set(fk, value);
        } else {
            self.set_extra_joined(name, &value);
        }
    }

    pub fn clear_all(&mut self) {
        *self = Self::default();
    }

    /// Returns all non-empty standard and extended fields for the Extended Tags (`Alt+T`) dialog.
    pub fn all_entries(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for fk in FieldKey::ALL {
            let val = self.get(fk);
            if !val.is_empty() {
                out.push((fk.canonical_name().to_string(), val.to_string()));
            }
        }
        for (k, vals) in &self.extra {
            if !vals.is_empty() {
                out.push((k.clone(), vals.join(r"\\")));
            }
        }
        out
    }

    /// Formats track as `track/track_total` or just `track` for table display.
    pub fn formatted_track(&self) -> String {
        match (self.track.trim(), self.track_total.trim()) {
            ("", _) => String::new(),
            (t, "") => t.to_string(),
            (t, tot) => format!("{t}/{tot}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterInfo {
    pub title: String,
    pub start_ms: u64,
    pub end_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AudioProperties {
    pub duration_secs: u64,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub channels: Option<u8>,
    pub bit_depth: Option<u8>,
    pub is_vbr: Option<bool>,
    #[serde(default)]
    pub channel_mode: Option<String>,
    pub format_name: String,
}

impl AudioProperties {
    pub fn formatted_duration(&self) -> String {
        let mins = self.duration_secs / 60;
        let secs = self.duration_secs % 60;
        format!("{mins}:{secs:02}")
    }

    pub fn formatted_bitrate(&self) -> String {
        match self.bitrate_kbps {
            Some(kbps) => format!("{kbps} kbps"),
            None => "-".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FieldDiff {
    pub field: FieldKey,
    pub old_value: String,
    pub new_value: String,
}

#[derive(Debug, Clone)]
pub struct Track {
    pub id: u64,
    pub path: PathBuf,
    pub file_name: String,
    pub original_tags: TagData,
    pub current_tags: TagData,
    pub original_has_cover: bool,
    pub original_cover_count: usize,
    pub cover_edit: CoverEdit,
    pub properties: AudioProperties,
    pub tag_summary: String,
    pub tag_read: String,
    pub file_size_bytes: u64,
    pub file_mod_date: String,
    pub file_create_date: String,
    pub subsong_index: Option<u32>,
    pub subsong_count: Option<u32>,
    pub last_error: Option<String>,
}

impl Track {
    pub fn is_field_dirty(&self, key: FieldKey) -> bool {
        self.current_tags.get(key) != self.original_tags.get(key)
    }

    pub fn is_dirty(&self) -> bool {
        self.current_tags != self.original_tags || self.cover_edit.is_dirty()
    }

    pub fn diffs(&self) -> Vec<FieldDiff> {
        let mut diffs = Vec::new();
        for key in FieldKey::ALL {
            let old_val = self.original_tags.get(key);
            let new_val = self.current_tags.get(key);
            if old_val != new_val {
                diffs.push(FieldDiff {
                    field: key,
                    old_value: old_val.to_string(),
                    new_value: new_val.to_string(),
                });
            }
        }
        diffs
    }

    pub fn extra_diffs(&self) -> Vec<(String, String, String)> {
        let mut diffs = Vec::new();
        let mut keys: std::collections::BTreeSet<&String> =
            self.original_tags.extra.keys().collect();
        keys.extend(self.current_tags.extra.keys());
        for k in keys {
            let old_v = self.original_tags.get_extra_joined(k);
            let new_v = self.current_tags.get_extra_joined(k);
            if old_v != new_v {
                diffs.push((k.clone(), old_v, new_v));
            }
        }
        diffs
    }

    pub fn revert_field(&mut self, key: FieldKey) {
        let orig = self.original_tags.get(key).to_string();
        self.current_tags.set(key, orig);
    }

    pub fn revert_all(&mut self) {
        self.current_tags = self.original_tags.clone();
        self.cover_edit = CoverEdit::Unchanged {
            cover_count: self.original_cover_count,
        };
        self.last_error = None;
    }

    pub fn mark_saved(&mut self) {
        self.original_tags = self.current_tags.clone();
        let count = self.cover_edit.cover_count();
        self.original_has_cover = count > 0;
        self.original_cover_count = count;
        self.cover_edit = CoverEdit::Unchanged { cover_count: count };
        self.last_error = None;
    }

    pub fn update_path(&mut self, new_path: PathBuf) {
        if let Some(name) = new_path.file_name().and_then(|n| n.to_str()) {
            self.file_name = name.to_string();
        }
        self.path = new_path;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MultiFieldValue {
    Same(String),
    Keep,
}

impl MultiFieldValue {
    pub fn is_keep(&self) -> bool {
        matches!(self, MultiFieldValue::Keep)
    }
}

impl fmt::Display for MultiFieldValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MultiFieldValue::Same(v) => f.write_str(v),
            MultiFieldValue::Keep => f.write_str("<keep>"),
        }
    }
}

/// Computes the `<keep>` state for a given field across a slice of selected tracks.
pub fn aggregate_field<'a>(tracks: impl Iterator<Item = &'a Track>, key: FieldKey) -> MultiFieldValue {
    let mut iter = tracks;
    let Some(first) = iter.next() else {
        return MultiFieldValue::Same(String::new());
    };
    let first_val = first.current_tags.get(key);
    for track in iter {
        if track.current_tags.get(key) != first_val {
            return MultiFieldValue::Keep;
        }
    }
    MultiFieldValue::Same(first_val.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MultiCoverSummary {
    Empty,
    None,
    SingleLoaded(Vec<CoverArt>),
    SingleOnDisk,
    Mixed,
}

#[derive(Debug, Clone)]
pub struct TrackSnapshot {
    pub track_id: u64,
    pub tags: TagData,
    pub cover_edit: CoverEdit,
}

impl TrackSnapshot {
    pub fn from_track(track: &Track) -> Self {
        Self {
            track_id: track.id,
            tags: track.current_tags.clone(),
            cover_edit: track.cover_edit.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum HistoryPayload {
    Tags {
        before: Vec<TrackSnapshot>,
        after: Vec<TrackSnapshot>,
    },
    Rename {
        /// (track_id, old_path, new_path)
        moves: Vec<(u64, PathBuf, PathBuf)>,
    },
}

#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub label: String,
    pub payload: HistoryPayload,
    pub coalesce_tag: Option<(u64, FieldKey)>,
}

#[derive(Debug, Default)]
pub struct UndoHistory {
    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
}

impl UndoHistory {
    const MAX_ENTRIES: usize = 64;

    pub fn push(&mut self, entry: HistoryEntry) {
        let is_empty = match &entry.payload {
            HistoryPayload::Tags { before, .. } => before.is_empty(),
            HistoryPayload::Rename { moves } => moves.is_empty(),
        };
        if is_empty {
            return;
        }
        self.redo_stack.clear();

        if let Some(tag) = entry.coalesce_tag
            && let HistoryPayload::Tags {
                after: new_after, ..
            } = &entry.payload
            && let Some(last) = self.undo_stack.last_mut()
            && last.coalesce_tag == Some(tag)
            && let HistoryPayload::Tags { after, .. } = &mut last.payload
            && after.len() == new_after.len()
        {
            *after = new_after.clone();
            return;
        }

        self.undo_stack.push(entry);
        if self.undo_stack.len() > Self::MAX_ENTRIES {
            self.undo_stack.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo_stack.last().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo_stack.last().map(|e| e.label.as_str())
    }

    pub fn pop_undo(&mut self) -> Option<HistoryEntry> {
        let entry = self.undo_stack.pop()?;
        self.redo_stack.push(entry.clone());
        Some(entry)
    }

    pub fn pop_redo(&mut self) -> Option<HistoryEntry> {
        let entry = self.redo_stack.pop()?;
        self.undo_stack.push(entry.clone());
        Some(entry)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}
