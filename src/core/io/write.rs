use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};

use lofty::TextEncoding;
use lofty::aac::AacFile;
use lofty::ape::{ApeFile, ApeItem, ApeTag};
use lofty::config::{ParseOptions, ParsingMode, WriteOptions};
use lofty::dsf::DsfFile;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::id3::v1::Id3v1Tag;
use lofty::id3::v2::{
    BinaryFrame, CommentFrame, ExtendedTextFrame, ExtendedUrlFrame, Frame, FrameFlags, FrameId,
    GeneralEncapsulatedObject, Id3v2Tag, PopularimeterFrame, SyncTextContentType,
    SynchronizedTextFrame, TimestampFormat, UniqueFileIdentifierFrame, UnsynchronizedTextFrame,
};
use lofty::iff::aiff::{AiffFile, AiffTextChunks};
use lofty::iff::dff::DffFile;
use lofty::iff::wav::{RiffInfoList, WavFile};
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::musepack::MpcFile;
use lofty::ogg::{OggPictureStorage, OpusFile, SpeexFile, VorbisFile, tag::VorbisComments};
use lofty::picture::{MimeType, Picture};
use lofty::probe::Probe;
use lofty::tag::items::Timestamp;
use lofty::tag::{Accessor, ItemKey, ItemValue, Tag, TagItem, TagType};
use lofty::wavpack::WavPackFile;

use super::mapping::{
    extra_name_to_item_key, extra_to_mp4_fourcc, is_asf_path, is_matroska_path,
    reverse_map_field,
};
use crate::core::model::{CoverEdit, TagData, Track};
use crate::core::settings::{FieldMappingRule, Id3v2Encoding, TagConfig, TagFamily};


fn apply_multi_string_field(tag: &mut Tag, key: ItemKey, value: &str, single_set: impl FnOnce(&mut Tag, String), remove: impl FnOnce(&mut Tag)) {
    let parts: Vec<String> = value
        .split(r"\\")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        remove(tag);
    } else if parts.len() == 1 {
        single_set(tag, parts.into_iter().next().unwrap());
    } else {
        tag.remove_key(key);
        for part in parts {
            tag.push(TagItem::new(key, ItemValue::Text(part)));
        }
    }
}

fn parse_u32_field(value: &str) -> Result<Option<u32>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<u32>()
        .map(Some)
        .map_err(|_| format!("Invalid number: '{trimmed}'"))
}

#[derive(Debug, Clone, Default)]
pub struct SaveOptions {
    pub use_id3v23: bool,
    pub remove_others: bool,
    pub tag_config: TagConfig,
    pub preserve_mtime: bool,
    pub field_mappings: Vec<FieldMappingRule>,
    pub library_db_path: Option<PathBuf>,
}

impl SaveOptions {
    pub fn effective_id3v2_encoding(&self) -> Id3v2Encoding {
        if self.tag_config.id3v2_encoding != Id3v2Encoding::V24Utf8 {
            self.tag_config.id3v2_encoding
        } else if self.use_id3v23 {
            Id3v2Encoding::V23Utf16
        } else {
            Id3v2Encoding::V24Utf8
        }
    }

    pub fn effective_text_encoding(&self) -> TextEncoding {
        match self.effective_id3v2_encoding() {
            Id3v2Encoding::V24Utf8 => TextEncoding::UTF8,
            Id3v2Encoding::V23Utf16 => TextEncoding::UTF16,
            Id3v2Encoding::V23Iso8859_1 => TextEncoding::Latin1,
        }
    }
}

pub fn save_track(track: &Track) -> Result<(), String> {
    save_track_with_options(track, SaveOptions::default())
}

fn populate_generic_tag(
    tag: &mut Tag,
    track: &Track,
    family: Option<TagFamily>,
    rules: &[FieldMappingRule],
    include_pictures: bool,
) -> Result<Vec<(String, Vec<String>)>, String> {
    let tag_type = tag.tag_type();
    let tags = &track.current_tags;

    apply_multi_string_field(
        tag,
        ItemKey::TrackTitle,
        &tags.title,
        |t, v| t.set_title(v),
        |t| t.remove_title(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::TrackArtist,
        &tags.artist,
        |t, v| t.set_artist(v),
        |t| t.remove_artist(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::AlbumTitle,
        &tags.album,
        |t, v| t.set_album(v),
        |t| t.remove_album(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::AlbumArtist,
        &tags.album_artist,
        |t, v| {
            t.insert_text(ItemKey::AlbumArtist, v);
        },
        |t| t.remove_key(ItemKey::AlbumArtist),
    );
    apply_multi_string_field(
        tag,
        ItemKey::Composer,
        &tags.composer,
        |t, v| {
            t.insert_text(ItemKey::Composer, v);
        },
        |t| t.remove_key(ItemKey::Composer),
    );
    apply_multi_string_field(
        tag,
        ItemKey::Genre,
        &tags.genre,
        |t, v| t.set_genre(v),
        |t| t.remove_genre(),
    );
    apply_multi_string_field(
        tag,
        ItemKey::Comment,
        &tags.comment,
        |t, v| t.set_comment(v),
        |t| t.remove_comment(),
    );

    let year_trimmed = tags.year.trim();
    if year_trimmed.is_empty() {
        tag.remove_date();
        tag.remove_key(ItemKey::Year);
        tag.remove_key(ItemKey::RecordingDate);
    } else if let Ok(ts) = year_trimmed.parse::<Timestamp>()
        && ts.year > 0
    {
        tag.set_date(ts);
    } else {
        tag.insert_text(ItemKey::RecordingDate, year_trimmed.to_string());
    }

    match parse_u32_field(&tags.track)? {
        Some(n) => tag.set_track(n),
        None => tag.remove_track(),
    }
    match parse_u32_field(&tags.track_total)? {
        Some(n) => tag.set_track_total(n),
        None => tag.remove_track_total(),
    }
    match parse_u32_field(&tags.disc)? {
        Some(n) => tag.set_disk(n),
        None => tag.remove_disk(),
    }
    match parse_u32_field(&tags.disc_total)? {
        Some(n) => tag.set_disk_total(n),
        None => tag.remove_disk_total(),
    }

    let mut keys_to_sync: BTreeSet<String> = track.original_tags.extra.keys().cloned().collect();
    keys_to_sync.extend(tags.extra.keys().cloned());

    let mut unmapped_custom: Vec<(String, Vec<String>)> = Vec::new();
    for key_name in keys_to_sync {
        let raw_target = family
            .and_then(|fam| reverse_map_field(fam, &key_name, rules))
            .unwrap_or(&key_name);
        let vals = tags.extra.get(&key_name).cloned().unwrap_or_default();

        if let Some(item_key) = extra_name_to_item_key(raw_target, tag_type)
            .filter(|ik| ik.map_key(tag_type).is_some() || tag_type == TagType::VorbisComments)
        {
            tag.remove_key(item_key);
            if matches!(item_key, ItemKey::Bpm | ItemKey::IntegerBpm) {
                tag.remove_key(ItemKey::Bpm);
                tag.remove_key(ItemKey::IntegerBpm);
            }
            if matches!(item_key, ItemKey::Lyrics | ItemKey::UnsyncLyrics) {
                tag.remove_key(ItemKey::Lyrics);
                tag.remove_key(ItemKey::UnsyncLyrics);
            }
            for val in &vals {
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if item_key == ItemKey::IntegerBpm
                    && let Ok(float_bpm) = trimmed.parse::<f64>()
                {
                    let int_bpm = float_bpm.round() as u32;
                    tag.push(TagItem::new(
                        ItemKey::IntegerBpm,
                        ItemValue::Text(int_bpm.to_string()),
                    ));
                } else {
                    tag.push(TagItem::new(item_key, ItemValue::Text(trimmed.to_string())));
                }
            }
        } else {
            unmapped_custom.push((raw_target.to_string(), vals));
        }
    }

    if include_pictures && let CoverEdit::Modified(covers) = &track.cover_edit {
        while !tag.pictures().is_empty() {
            tag.remove_picture(0);
        }
        for art in covers {
            let mut builder = Picture::unchecked(art.data.as_ref().clone())
                .pic_type(art.pic_type.to_lofty())
                .mime_type(MimeType::from_str(&art.mime_type));
            if !art.description.is_empty() {
                builder = builder.description(art.description.clone());
            }
            tag.push_picture(builder.build());
        }
    }

    Ok(unmapped_custom)
}

fn set_frame_text_encoding(frame: &mut Frame<'_>, enc: TextEncoding) {
    match frame {
        Frame::Text(f) => f.encoding = enc,
        Frame::UserText(f) => f.encoding = enc,
        Frame::Comment(f) => f.encoding = enc,
        Frame::UnsynchronizedText(f) => f.encoding = enc,
        Frame::Timestamp(f) => f.encoding = enc,
        Frame::Picture(f) => f.encoding = enc,
        Frame::Ownership(f) => f.encoding = enc,
        _ => {}
    }
}

fn parse_lrc_line_to_ms(line: &str) -> Option<(u32, String)> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix('[')?;
    let (ts, lyric) = rest.split_once(']')?;
    let (min_s, sec_part) = ts.split_once(':')?;
    let mins: u32 = min_s.trim().parse().ok()?;
    let (secs, ms_part): (u32, u32) = if let Some((s, frac)) = sec_part.split_once('.') {
        let sec_val: u32 = s.trim().parse().ok()?;
        let frac_trimmed = frac.trim();
        let ms_val: u32 = match frac_trimmed.len() {
            0 => 0,
            1 => frac_trimmed.parse::<u32>().ok()? * 100,
            2 => frac_trimmed.parse::<u32>().ok()? * 10,
            _ => frac_trimmed[..3].parse::<u32>().ok()?,
        };
        (sec_val, ms_val)
    } else {
        (sec_part.trim().parse().ok()?, 0)
    };
    Some((mins * 60_000 + secs * 1000 + ms_part, lyric.trim().to_string()))
}

fn build_updated_id3v2(
    existing: Option<Id3v2Tag>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<Id3v2Tag, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Id3v2));
    let custom = populate_generic_tag(&mut tag, track, Some(TagFamily::Id3v2), &opts.field_mappings, true)?;
    let mut id3v2 = Id3v2Tag::from(tag);
    let enc = opts.effective_text_encoding();
    let default_lang = opts.tag_config.effective_id3v2_lang();
    let write_opts = WriteOptions::new().use_id3v23(opts.effective_id3v2_encoding().is_v23());

    // Handle explicit removal of UFID/PRIV/GEOB frames when user cleared them in Extended Tags
    let removed_raw_keys: Vec<String> = track
        .original_tags
        .extra
        .keys()
        .filter(|k| {
            (k.starts_with("UFID:") || k.starts_with("PRIV:") || k.starts_with("GEOB:"))
                && !track.current_tags.extra.contains_key(*k)
        })
        .cloned()
        .collect();
    if !removed_raw_keys.is_empty() {
        let kept: Vec<Frame<'static>> = id3v2
            .into_iter()
            .filter(|f| match f {
                Frame::UniqueFileIdentifier(u) => {
                    let k = format!("UFID:{}", u.owner.trim().to_ascii_uppercase());
                    !removed_raw_keys.contains(&k)
                }
                Frame::Private(p) => {
                    let k = format!("PRIV:{}", p.owner.trim().to_ascii_uppercase());
                    !removed_raw_keys.contains(&k)
                }
                Frame::Binary(bf) if bf.id().as_str() == "GEOB" => {
                    if let Ok(geob) =
                        GeneralEncapsulatedObject::parse(&bf.data, ParsingMode::Relaxed, bf.flags())
                    {
                        let desc = geob
                            .descriptor
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .or(geob.file_name.as_deref())
                            .unwrap_or("OBJECT");
                        let k = format!("GEOB:{}", desc.to_ascii_uppercase());
                        !removed_raw_keys.contains(&k)
                    } else {
                        true
                    }
                }
                _ => true,
            })
            .collect();
        let mut rebuilt = Id3v2Tag::new();
        for f in kept {
            let _ = rebuilt.insert(f);
        }
        id3v2 = rebuilt;
    }

    if !custom.is_empty() {
        let existing_descs: Vec<String> = id3v2
            .iter()
            .filter_map(|f| match f {
                Frame::UserText(ut) => Some(ut.description.to_string()),
                _ => None,
            })
            .collect();

        let playcounter_override: Option<u64> = custom
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("PLAYCOUNTER"))
            .and_then(|(_, vals)| vals.first())
            .and_then(|s| s.trim().parse::<u64>().ok());

        for (raw_key, vals) in &custom {
            let cleaned: Vec<&str> = vals.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
            if cleaned.is_empty() {
                continue;
            }
            let key_upper = raw_key.to_ascii_uppercase();

            if let Some(comm_spec) = key_upper.strip_prefix("COMMENT:") {
                let (lang, target_desc) = if let Some((l_part, d_part)) = comm_spec.split_once(':')
                    && l_part.len() == 3
                    && l_part.bytes().all(|b| b.is_ascii_alphabetic())
                {
                    let lb = l_part.to_ascii_lowercase();
                    let b = lb.as_bytes();
                    ([b[0], b[1], b[2]], d_part.trim().to_string())
                } else if comm_spec.len() == 3
                    && comm_spec.bytes().all(|b| b.is_ascii_alphabetic())
                    && !comm_spec.eq_ignore_ascii_case("ENG")
                {
                    let lb = comm_spec.to_ascii_lowercase();
                    let b = lb.as_bytes();
                    ([b[0], b[1], b[2]], String::new())
                } else {
                    (default_lang, comm_spec.trim().to_string())
                };
                let frames_kept: Vec<Frame<'static>> = id3v2
                    .into_iter()
                    .filter(|f| {
                        !matches!(f, Frame::Comment(cf) if cf.description.eq_ignore_ascii_case(&target_desc) && cf.language == lang)
                    })
                    .collect();
                let flags = FrameFlags::default();
                let _ = flags;
                let mut rebuilt = Id3v2Tag::new();
                for f in frames_kept {
                    let _ = rebuilt.insert(f);
                }
                let _ = rebuilt.insert(Frame::Comment(CommentFrame::new(
                    enc,
                    lang,
                    Cow::Owned(target_desc),
                    Cow::Owned(cleaned.join("\0")),
                )));
                id3v2 = rebuilt;
                continue;
            }

            if key_upper == "WXXX" || key_upper.starts_with("WXXX:") {
                let target_desc = key_upper
                    .strip_prefix("WXXX:")
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let frames_kept: Vec<Frame<'static>> = id3v2
                    .into_iter()
                    .filter(|f| {
                        !matches!(f, Frame::UserUrl(uf) if uf.description.eq_ignore_ascii_case(&target_desc))
                    })
                    .collect();
                let mut rebuilt = Id3v2Tag::new();
                for f in frames_kept {
                    let _ = rebuilt.insert(f);
                }
                let _ = rebuilt.insert(Frame::UserUrl(ExtendedUrlFrame::new(
                    enc,
                    Cow::Owned(target_desc),
                    Cow::Owned(cleaned[0].to_string()),
                )));
                id3v2 = rebuilt;
                continue;
            }

            if let Some(uslt_spec) = key_upper.strip_prefix("UNSYNCEDLYRICS:") {
                let (lang, target_desc) = if let Some((l_part, d_part)) = uslt_spec.split_once(':')
                    && l_part.len() == 3
                    && l_part.bytes().all(|b| b.is_ascii_alphabetic())
                {
                    let lb = l_part.to_ascii_lowercase();
                    let b = lb.as_bytes();
                    ([b[0], b[1], b[2]], d_part.trim().to_string())
                } else if uslt_spec.len() == 3 && uslt_spec.bytes().all(|b| b.is_ascii_alphabetic()) {
                    let lb = uslt_spec.to_ascii_lowercase();
                    let b = lb.as_bytes();
                    ([b[0], b[1], b[2]], String::new())
                } else {
                    (default_lang, uslt_spec.trim().to_string())
                };
                let frames_kept: Vec<Frame<'static>> = id3v2
                    .into_iter()
                    .filter(|f| {
                        !matches!(f, Frame::UnsynchronizedText(uf) if uf.description.eq_ignore_ascii_case(&target_desc) && uf.language == lang)
                    })
                    .collect();
                let mut rebuilt = Id3v2Tag::new();
                for f in frames_kept {
                    let _ = rebuilt.insert(f);
                }
                let _ = rebuilt.insert(Frame::UnsynchronizedText(UnsynchronizedTextFrame::new(
                    enc,
                    lang,
                    Cow::Owned(target_desc),
                    Cow::Owned(cleaned.join("\n")),
                )));
                id3v2 = rebuilt;
                continue;
            }

            if key_upper.starts_with("UFID:") {
                let owner = raw_key.split_once(':').map(|(_, o)| o.trim()).unwrap_or("");
                if !owner.is_empty() {
                    let frames_kept: Vec<Frame<'static>> = id3v2
                        .into_iter()
                        .filter(|f| {
                            !matches!(f, Frame::UniqueFileIdentifier(u) if u.owner.eq_ignore_ascii_case(owner))
                        })
                        .collect();
                    let mut rebuilt = Id3v2Tag::new();
                    for f in frames_kept {
                        let _ = rebuilt.insert(f);
                    }
                    let _ = rebuilt.insert(Frame::UniqueFileIdentifier(
                        UniqueFileIdentifierFrame::new(
                            Cow::Owned(owner.to_string()),
                            Cow::Owned(cleaned[0].as_bytes().to_vec()),
                        ),
                    ));
                    id3v2 = rebuilt;
                }
                continue;
            }

            if key_upper.starts_with("PRIV:") || key_upper.starts_with("GEOB:") {
                continue;
            }

            if key_upper == "POPULARIMETER" || key_upper == "POPM" {
                let parts: Vec<&str> = cleaned[0].split('|').collect();
                let (email, rating, counter) = if parts.len() >= 3 {
                    (
                        parts[0].trim().to_string(),
                        parts[1].trim().parse::<u8>().unwrap_or(0),
                        parts[2].trim().parse::<u64>().unwrap_or(0),
                    )
                } else if parts.len() == 2 {
                    (
                        parts[0].trim().to_string(),
                        parts[1].trim().parse::<u8>().unwrap_or(0),
                        playcounter_override.unwrap_or(0),
                    )
                } else {
                    (
                        String::new(),
                        cleaned[0].parse::<u8>().unwrap_or(0),
                        playcounter_override.unwrap_or(0),
                    )
                };
                let frames_kept: Vec<Frame<'static>> = id3v2
                    .into_iter()
                    .filter(|f| {
                        !matches!(f, Frame::Popularimeter(p) if p.email.eq_ignore_ascii_case(&email))
                    })
                    .collect();
                let mut rebuilt = Id3v2Tag::new();
                for f in frames_kept {
                    let _ = rebuilt.insert(f);
                }
                let _ = rebuilt.insert(Frame::Popularimeter(PopularimeterFrame::new(
                    email, rating, counter,
                )));
                id3v2 = rebuilt;
                continue;
            }

            if key_upper == "PLAYCOUNTER" {
                // Skip generating TXXX:PLAYCOUNTER if POPULARIMETER was already set, or update POPM counter.
                if !custom
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("POPULARIMETER") || k.eq_ignore_ascii_case("POPM"))
                    && let Ok(cnt) = cleaned[0].parse::<u64>()
                {
                    let mut updated_existing = false;
                    let mut frames_new = Vec::new();
                    for f in id3v2.into_iter() {
                        match f {
                            Frame::Popularimeter(mut p) if !updated_existing => {
                                p.counter = cnt;
                                updated_existing = true;
                                frames_new.push(Frame::Popularimeter(p));
                            }
                            other => frames_new.push(other),
                        }
                    }
                    if !updated_existing {
                        frames_new.push(Frame::Popularimeter(PopularimeterFrame::new("", 0, cnt)));
                    }
                    let mut rebuilt = Id3v2Tag::new();
                    for f in frames_new {
                        let _ = rebuilt.insert(f);
                    }
                    id3v2 = rebuilt;
                }
                continue;
            }

            if key_upper == "SYNCEDLYRICS" || key_upper == "SYLT" {
                let entries: Vec<(u32, String)> = cleaned
                    .join("\n")
                    .lines()
                    .filter_map(parse_lrc_line_to_ms)
                    .collect();
                if !entries.is_empty() {
                    let sylt = SynchronizedTextFrame::new(
                        enc,
                        default_lang,
                        TimestampFormat::MS,
                        SyncTextContentType::Lyrics,
                        None,
                        entries,
                    );
                    if let Ok(bytes) = sylt.as_bytes(write_opts) {
                        let frames_kept: Vec<Frame<'static>> = id3v2
                            .into_iter()
                            .filter(|f| !matches!(f, Frame::Binary(bf) if bf.id().as_str() == "SYLT"))
                            .collect();
                        let mut rebuilt = Id3v2Tag::new();
                        for f in frames_kept {
                            let _ = rebuilt.insert(f);
                        }
                        let _ = rebuilt.insert(Frame::Binary(BinaryFrame::new(
                            FrameId::Valid(Cow::Borrowed("SYLT")),
                            bytes,
                        )));
                        id3v2 = rebuilt;
                        continue;
                    }
                }
            }

            for desc in &existing_descs {
                if desc.eq_ignore_ascii_case(raw_key) {
                    let _ = id3v2.remove_user_text(desc);
                }
            }
            id3v2.insert(Frame::UserText(ExtendedTextFrame::new(
                enc,
                Cow::Owned(key_upper),
                Cow::Owned(cleaned.join("\0")),
            )));
        }
    }

    let flags = *id3v2.flags();
    let all_frames: Vec<Frame<'static>> = id3v2.into_iter().collect();
    let mut encoded = Id3v2Tag::new();
    encoded.set_flags(flags);
    for mut frame in all_frames {
        set_frame_text_encoding(&mut frame, enc);
        let _ = encoded.insert(frame);
    }

    Ok(encoded)
}

fn build_updated_vorbis(
    existing: Option<VorbisComments>,
    track: &Track,
    opts: &SaveOptions,
    include_pictures: bool,
) -> Result<VorbisComments, String> {
    let mut tag = existing
        .map(Tag::from)
        .unwrap_or_else(|| Tag::new(TagType::VorbisComments));
    let custom = populate_generic_tag(
        &mut tag,
        track,
        Some(TagFamily::Vorbis),
        &opts.field_mappings,
        include_pictures,
    )?;
    let mut vc = VorbisComments::from(tag);

    for (raw_key, vals) in custom {
        let key_upper = raw_key.trim().to_ascii_uppercase();
        if key_upper.is_empty() {
            continue;
        }
        // Case-insensitive remove via insert + remove
        vc.insert(key_upper.clone(), String::new());
        let _ = vc.remove(&key_upper);
        for val in vals {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                vc.push(key_upper.clone(), trimmed.to_string());
            }
        }
    }

    Ok(vc)
}

fn build_updated_ape(
    existing: Option<ApeTag>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<ApeTag, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Ape));
    let custom = populate_generic_tag(&mut tag, track, Some(TagFamily::Ape), &opts.field_mappings, true)?;
    let mut ape = ApeTag::from(tag);

    for (raw_key, vals) in custom {
        let key_upper = raw_key.trim().to_ascii_uppercase();
        if key_upper.is_empty() {
            continue;
        }
        ape.remove(&key_upper);
        let cleaned: Vec<&str> = vals.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
        if !cleaned.is_empty()
            && let Ok(item) = ApeItem::new(key_upper, ItemValue::Text(cleaned.join("\0")))
        {
            ape.insert(item);
        }
    }

    Ok(ape)
}

fn build_updated_ilst(
    existing: Option<Ilst>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<Ilst, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Mp4Ilst));
    let custom = populate_generic_tag(&mut tag, track, Some(TagFamily::Mp4), &opts.field_mappings, true)?;
    let mut ilst = Ilst::from(tag);

    for (raw_key, vals) in custom {
        let key_name = raw_key.trim();
        if key_name.is_empty() {
            continue;
        }
        if let Some((fourcc, is_bool)) = extra_to_mp4_fourcc(key_name) {
            let ident = AtomIdent::Fourcc(fourcc);
            let _ = ilst.remove(&ident);
            if let Some(first) = vals.iter().map(|s| s.trim()).find(|s| !s.is_empty()) {
                let data = if is_bool {
                    let b = first == "1"
                        || first.eq_ignore_ascii_case("true")
                        || first.eq_ignore_ascii_case("yes");
                    AtomData::Bool(b)
                } else if let Ok(n) = first.parse::<u32>() {
                    AtomData::UnsignedInteger(n)
                } else {
                    AtomData::UTF8(first.to_string())
                };
                ilst.insert(Atom::new(ident, data));
            }
            continue;
        }
        let ident = AtomIdent::Freeform {
            mean: Cow::Borrowed("com.apple.iTunes"),
            name: Cow::Owned(key_name.to_ascii_uppercase()),
        };
        let _ = ilst.remove(&ident);
        for val in vals {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                ilst.insert(Atom::new(
                    ident.clone(),
                    AtomData::UTF8(trimmed.to_string()),
                ));
            }
        }
    }

    Ok(ilst)
}

fn populate_id3v1(id3v1: &mut Id3v1Tag, track: &Track) {
    let tags = &track.current_tags;
    let first_part = |s: &str| -> String {
        s.split(r"\\")
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let set_or_rm = |val: String, set: &mut dyn FnMut(String), rm: &mut dyn FnMut()| {
        if val.is_empty() {
            rm();
        } else {
            set(val);
        }
    };
    let title = first_part(&tags.title);
    if title.is_empty() { id3v1.remove_title(); } else { id3v1.set_title(title); }
    let artist = first_part(&tags.artist);
    if artist.is_empty() { id3v1.remove_artist(); } else { id3v1.set_artist(artist); }
    let album = first_part(&tags.album);
    if album.is_empty() { id3v1.remove_album(); } else { id3v1.set_album(album); }
    let comment = first_part(&tags.comment);
    if comment.is_empty() { id3v1.remove_comment(); } else { id3v1.set_comment(comment); }
    let genre = first_part(&tags.genre);
    if genre.is_empty() { id3v1.remove_genre(); } else { id3v1.set_genre(genre); }
    let year_num = tags.year.trim().chars().take(4).collect::<String>().parse::<u16>().ok();
    if let Some(y) = year_num {
        id3v1.set_date(Timestamp { year: y, ..Default::default() });
    } else {
        id3v1.remove_date();
    }
    if let Ok(Some(tr)) = parse_u32_field(&tags.track) {
        id3v1.set_track(tr);
    } else {
        id3v1.remove_track();
    }
    let _ = set_or_rm;
}

pub fn save_track_with_options(track: &Track, opts: SaveOptions) -> Result<(), String> {
    let orig_mtime = if opts.preserve_mtime {
        fs::metadata(&track.path).and_then(|m| m.modified()).ok()
    } else {
        None
    };

    if is_asf_path(&track.path) {
        crate::core::asf::save_asf_tags_with_mappings(
            &track.path,
            &track.current_tags,
            &track.cover_edit,
            &opts.field_mappings,
        )?;
        if let Some(mtime) = orig_mtime
            && let Ok(f) = OpenOptions::new().write(true).open(&track.path)
        {
            let _ = f.set_modified(mtime);
        }
        return Ok(());
    }

    if is_matroska_path(&track.path) {
        crate::core::matroska::save_matroska_tags_with_mappings(
            &track.path,
            &track.current_tags,
            &track.cover_edit,
            &opts.field_mappings,
        )?;
        if let Some(mtime) = orig_mtime
            && let Ok(f) = OpenOptions::new().write(true).open(&track.path)
        {
            let _ = f.set_modified(mtime);
        }
        return Ok(());
    }

    if crate::core::ape_ext::is_ape_ext_path(&track.path) {
        crate::core::ape_ext::save_ape_ext_tags(
            &track.path,
            &track.current_tags,
            &track.cover_edit,
            &opts.tag_config,
            &opts.field_mappings,
        )?;
        if let Some(mtime) = orig_mtime
            && let Ok(f) = OpenOptions::new().write(true).open(&track.path)
        {
            let _ = f.set_modified(mtime);
        }
        return Ok(());
    }

    let enc_v23 = opts.effective_id3v2_encoding().is_v23();
    let write_opts = WriteOptions::new()
        .use_id3v23(enc_v23)
        .remove_others(opts.remove_others);

    let probe = Probe::open(&track.path)
        .map_err(|e| format!("Failed to open before save ({}): {e}", track.path.display()))?
        .guess_file_type()
        .map_err(|e| format!("Failed to probe before save ({}): {e}", track.path.display()))?;
    let parse_opts = ParseOptions::new();

    match probe.file_type() {
        Some(FileType::Mpeg) => {
            let mut r = probe.into_inner();
            let mut mpeg = MpegFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP3 before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.id3v2 {
                mpeg.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = mpeg.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, &opts)?;
                mpeg.set_id3v2(updated);
            }

            if opts.tag_config.remove.id3v1 || (opts.remove_others && opts.tag_config.write.id3v2 && !opts.tag_config.write.id3v1) {
                mpeg.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = mpeg.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                mpeg.set_id3v1(v1);
            }

            if opts.tag_config.remove.ape || (opts.remove_others && opts.tag_config.write.id3v2 && !opts.tag_config.write.ape) {
                mpeg.remove_ape();
            } else if opts.tag_config.write.ape {
                let existing = mpeg.ape().cloned();
                let updated = build_updated_ape(existing, track, &opts)?;
                mpeg.set_ape(updated);
            }

            mpeg.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save MP3 ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Flac) => {
            let mut r = probe.into_inner();
            let mut flac = FlacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read FLAC before save: {e}"))?;
            drop(r);

            let existing = flac.vorbis_comments().cloned();
            let updated = build_updated_vorbis(existing, track, &opts, false)?;
            flac.set_vorbis_comments(updated);

            if let CoverEdit::Modified(covers) = &track.cover_edit {
                flac.remove_pictures();
                for art in covers {
                    let mut builder = Picture::unchecked(art.data.as_ref().clone())
                        .pic_type(art.pic_type.to_lofty())
                        .mime_type(MimeType::from_str(&art.mime_type));
                    if !art.description.is_empty() {
                        builder = builder.description(art.description.clone());
                    }
                    let _ = flac.insert_picture(builder.build(), None);
                }
            }

            flac.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save FLAC ({}): {e}", track.path.display()))?;
            if opts.tag_config.remove.id3v2 || opts.remove_others {
                let _ = TagType::Id3v2.remove_from_path(&track.path, write_opts);
            }
        }
        Some(FileType::Vorbis) => {
            let mut r = probe.into_inner();
            let mut vf = VorbisFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Vorbis before save: {e}"))?;
            drop(r);

            let existing = vf.vorbis_comments().clone();
            let updated = build_updated_vorbis(Some(existing), track, &opts, true)?;
            *vf.vorbis_comments_mut() = updated;

            vf.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save Vorbis ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Opus) => {
            let mut r = probe.into_inner();
            let mut of = OpusFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Opus before save: {e}"))?;
            drop(r);

            let existing = of.vorbis_comments().clone();
            let updated = build_updated_vorbis(Some(existing), track, &opts, true)?;
            *of.vorbis_comments_mut() = updated;

            of.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save Opus ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Speex) => {
            let mut r = probe.into_inner();
            let mut sf = SpeexFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Speex before save: {e}"))?;
            drop(r);

            let existing = sf.vorbis_comments().clone();
            let updated = build_updated_vorbis(Some(existing), track, &opts, true)?;
            *sf.vorbis_comments_mut() = updated;

            sf.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save Speex ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Mp4) => {
            let mut r = probe.into_inner();
            let mut mp4 = Mp4File::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP4 before save: {e}"))?;
            drop(r);

            let existing = mp4.ilst().cloned();
            let updated = build_updated_ilst(existing, track, &opts)?;
            mp4.set_ilst(updated);

            mp4.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save MP4 ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Ape) => {
            let mut r = probe.into_inner();
            let mut ape_f = ApeFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read APE before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.ape {
                ape_f.remove_ape();
            } else if opts.tag_config.write.ape || !opts.tag_config.write.id3v1 {
                let existing = ape_f.ape().cloned();
                let updated = build_updated_ape(existing, track, &opts)?;
                ape_f.set_ape(updated);
            }
            if opts.tag_config.remove.id3v1 || opts.remove_others {
                ape_f.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = ape_f.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                ape_f.set_id3v1(v1);
            }

            ape_f.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save APE ({}): {e}", track.path.display()))?;
        }
        Some(FileType::WavPack) => {
            let mut r = probe.into_inner();
            let mut wv = WavPackFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read WavPack before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.ape {
                wv.remove_ape();
            } else {
                let existing = wv.ape().cloned();
                let updated = build_updated_ape(existing, track, &opts)?;
                wv.set_ape(updated);
            }
            if opts.tag_config.remove.id3v1 || opts.remove_others {
                wv.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = wv.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                wv.set_id3v1(v1);
            }

            wv.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save WavPack ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Mpc) => {
            let mut r = probe.into_inner();
            let mut mpc = MpcFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MPC before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.ape {
                mpc.remove_ape();
            } else {
                let existing = mpc.ape().cloned();
                let updated = build_updated_ape(existing, track, &opts)?;
                mpc.set_ape(updated);
            }
            if opts.tag_config.remove.id3v1 || opts.remove_others {
                mpc.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = mpc.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                mpc.set_id3v1(v1);
            }

            mpc.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save MPC ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Wav) => {
            let mut r = probe.into_inner();
            let mut wav = WavFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read WAV before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.id3v2 {
                wav.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = wav.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, &opts)?;
                wav.set_id3v2(updated);
            }
            if opts.remove_others && opts.tag_config.write.id3v2 {
                wav.remove_riff_info();
            } else {
                let mut riff_tag = wav
                    .riff_info()
                    .cloned()
                    .map(Tag::from)
                    .unwrap_or_else(|| Tag::new(TagType::RiffInfo));
                let _ = populate_generic_tag(
                    &mut riff_tag,
                    track,
                    Some(TagFamily::Riff),
                    &opts.field_mappings,
                    false,
                )?;
                wav.set_riff_info(RiffInfoList::from(riff_tag));
            }
            wav.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save WAV ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Aiff) => {
            let mut r = probe.into_inner();
            let mut aiff = AiffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read AIFF before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.id3v2 {
                aiff.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = aiff.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, &opts)?;
                aiff.set_id3v2(updated);
            }
            if opts.remove_others && opts.tag_config.write.id3v2 {
                aiff.remove_text_chunks();
            } else {
                let mut text_tag = aiff
                    .text_chunks()
                    .cloned()
                    .map(Tag::from)
                    .unwrap_or_else(|| Tag::new(TagType::AiffText));
                let _ = populate_generic_tag(
                    &mut text_tag,
                    track,
                    None,
                    &opts.field_mappings,
                    false,
                )?;
                aiff.set_text_chunks(AiffTextChunks::from(text_tag));
            }
            aiff.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save AIFF ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Dsf) => {
            let mut r = probe.into_inner();
            let mut dsf = DsfFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DSF before save: {e}"))?;
            drop(r);

            let existing = dsf.id3v2().cloned();
            let updated = build_updated_id3v2(existing, track, &opts)?;
            dsf.set_id3v2(updated);
            dsf.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save DSF ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Dff) => {
            let mut r = probe.into_inner();
            let mut dff = DffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DFF before save: {e}"))?;
            drop(r);

            let existing = dff.id3v2().cloned();
            let updated = build_updated_id3v2(existing, track, &opts)?;
            dff.set_id3v2(updated);
            dff.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save DFF ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Aac) => {
            let mut r = probe.into_inner();
            let mut aac = AacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read AAC before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.id3v2 {
                aac.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = aac.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, &opts)?;
                aac.set_id3v2(updated);
            }
            if opts.tag_config.remove.id3v1 || opts.remove_others {
                aac.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = aac.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                aac.set_id3v1(v1);
            }

            aac.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save AAC ({}): {e}", track.path.display()))?;
        }
        _ => {
            let mut tagged_file = probe
                .read()
                .map_err(|e| format!("Failed to read before save: {e}"))?;
            let primary_type = tagged_file.primary_tag_type();
            if tagged_file.tag(primary_type).is_none() {
                tagged_file.insert_tag(Tag::new(primary_type));
            }
            let tag = tagged_file
                .tag_mut(primary_type)
                .ok_or_else(|| "Failed to create tag for file.".to_string())?;
            let _ = populate_generic_tag(tag, track, None, &opts.field_mappings, true)?;
            tagged_file
                .save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save file ({}): {e}", track.path.display()))?;
        }
    }

    if let Some(mtime) = orig_mtime
        && let Ok(f) = OpenOptions::new().write(true).open(&track.path)
    {
        let _ = f.set_modified(mtime);
    }

    Ok(())
}

pub fn strip_all_tags_from_path(path: &Path) -> Result<String, String> {
    if is_asf_path(path) {
        crate::core::asf::save_asf_tags(
            path,
            &TagData::default(),
            &CoverEdit::Modified(Vec::new()),
        )?;
        return Ok("-".to_string());
    }
    if is_matroska_path(path) {
        crate::core::matroska::save_matroska_tags(
            path,
            &TagData::default(),
            &CoverEdit::Modified(Vec::new()),
        )?;
        return Ok("-".to_string());
    }
    if crate::core::ape_ext::is_ape_ext_path(path) {
        crate::core::ape_ext::strip_ape_ext_tags(path)?;
        return Ok("-".to_string());
    }

    let tagged_file = Probe::open(path)
        .map_err(|e| format!("Failed to open file ({}): {e}", path.display()))?
        .read()
        .map_err(|e| format!("Failed to read file ({}): {e}", path.display()))?;
    let types: Vec<TagType> = tagged_file.tags().iter().map(|t| t.tag_type()).collect();
    drop(tagged_file);

    for tt in types {
        tt.remove_from_path(path, WriteOptions::default())
            .map_err(|e| format!("Failed to remove {:?} tag: {e}", tt))?;
    }
    Ok("-".to_string())
}

