use std::fs;
use std::path::{Path, PathBuf};

use lofty::ape::ApeTag;
use lofty::config::{ParseOptions, ParsingMode};
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::id3::v2::{Frame, GeneralEncapsulatedObject, Id3v2Tag, SynchronizedTextFrame};
use lofty::mp4::{AtomData, AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::musepack::MpcFile;
use lofty::ogg::{OggPictureStorage, OpusFile, SpeexFile, VorbisFile, tag::VorbisComments};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag, TagType};
use lofty::wavpack::WavPackFile;
use lofty::aac::AacFile;
use lofty::ape::ApeFile;
use lofty::dsf::DsfFile;
use lofty::iff::aiff::AiffFile;
use lofty::iff::dff::DffFile;
use lofty::iff::wav::WavFile;

use super::mapping::{
    apply_field_or_extra, format_label, is_asf_path, is_matroska_path, is_mp4_path,
    item_key_to_extra_name, map_source_field, mp4_fourcc_to_extra, push_extra_unique,
    tag_type_label,
};
use crate::core::model::{AudioProperties, CoverArt, CoverEdit, CoverKind, TagData, Track};
use crate::core::settings::{FieldMappingRule, TagConfig, TagFamily};

#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    pub tag_config: TagConfig,
    pub field_mappings: Vec<FieldMappingRule>,
    pub list_chapters_as_files: bool,
    pub library_enabled: bool,
    pub library_include_dirs: Vec<PathBuf>,
    pub library_db_path: Option<PathBuf>,
}


fn read_multi_joined(tag: &Tag, key: ItemKey) -> Option<String> {
    let vals: Vec<&str> = tag.get_strings(key).collect();
    if vals.is_empty() {
        None
    } else {
        Some(vals.join(r"\\"))
    }
}

fn read_generic_tag_into(
    tag: &Tag,
    family: Option<TagFamily>,
    rules: &[FieldMappingRule],
    tags: &mut TagData,
) {
    tags.title = read_multi_joined(tag, ItemKey::TrackTitle)
        .or_else(|| tag.title().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.artist = read_multi_joined(tag, ItemKey::TrackArtist)
        .or_else(|| tag.artist().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.album = read_multi_joined(tag, ItemKey::AlbumTitle)
        .or_else(|| tag.album().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.album_artist = read_multi_joined(tag, ItemKey::AlbumArtist).unwrap_or_default();
    tags.composer = read_multi_joined(tag, ItemKey::Composer).unwrap_or_default();
    tags.year = tag
        .date()
        .map(|d| d.to_string())
        .or_else(|| {
            tag.get_string(ItemKey::RecordingDate)
                .or_else(|| tag.get_string(ItemKey::Year))
                .map(str::to_owned)
        })
        .unwrap_or_default();
    tags.track = tag.track().map(|n| n.to_string()).unwrap_or_default();
    tags.track_total = tag.track_total().map(|n| n.to_string()).unwrap_or_default();
    tags.disc = tag.disk().map(|n| n.to_string()).unwrap_or_default();
    tags.disc_total = tag.disk_total().map(|n| n.to_string()).unwrap_or_default();
    tags.genre = read_multi_joined(tag, ItemKey::Genre)
        .or_else(|| tag.genre().map(|s| s.into_owned()))
        .unwrap_or_default();
    tags.comment = read_multi_joined(tag, ItemKey::Comment)
        .or_else(|| tag.comment().map(|s| s.into_owned()))
        .unwrap_or_default();

    let tag_type = tag.tag_type();
    for item in tag.items() {
        if let Some(extra_name) = item_key_to_extra_name(item.key())
            && let Some(txt) = item.value().text().or_else(|| item.value().locator())
            && !txt.is_empty()
        {
            let target = if let Some(fam) = family {
                let raw_name = item.key().map_key(tag_type).unwrap_or(extra_name);
                if rules.iter().any(|r| {
                    r.tag_family == fam && r.source_field.eq_ignore_ascii_case(raw_name)
                }) {
                    map_source_field(fam, raw_name, rules)
                } else {
                    extra_name.to_string()
                }
            } else {
                extra_name.to_string()
            };
            apply_field_or_extra(tags, &target, vec![txt.to_string()]);
        }
    }
}

fn read_id3v2_into(id3v2: &Id3v2Tag, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let generic = Tag::from(id3v2.clone());
    read_generic_tag_into(&generic, Some(TagFamily::Id3v2), rules, tags);

    for frame in id3v2.iter() {
        match frame {
            Frame::UserText(ut) => {
                let desc = ut.description.trim();
                if desc.is_empty() {
                    continue;
                }
                let mapped = map_source_field(TagFamily::Id3v2, desc, rules);
                let vals: Vec<String> = ut
                    .content
                    .split('\0')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !vals.is_empty() {
                    apply_field_or_extra(tags, &mapped, vals);
                }
            }
            Frame::Text(tf) => {
                let fid = tf.id().as_str();
                if let Some(rule) = rules.iter().find(|r| {
                    r.tag_family == TagFamily::Id3v2 && r.source_field.eq_ignore_ascii_case(fid)
                }) {
                    let vals: Vec<String> = tf
                        .value
                        .split('\0')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    apply_field_or_extra(tags, &rule.target_field.to_ascii_uppercase(), vals);
                }
            }
            Frame::Comment(cf) => {
                let desc = cf.description.trim();
                let content = cf.content.trim();
                if content.is_empty() {
                    continue;
                }
                let lang = std::str::from_utf8(&cf.language).unwrap_or("eng").to_ascii_uppercase();
                let raw_key = if desc.is_empty() {
                    if lang != "ENG" && !lang.trim().is_empty() {
                        format!("COMMENT:{lang}")
                    } else {
                        continue;
                    }
                } else if lang != "ENG" && !lang.trim().is_empty() {
                    format!("COMMENT:{lang}:{desc}")
                } else {
                    format!("COMMENT:{desc}")
                };
                let has_rule = rules.iter().any(|r| {
                    r.tag_family == TagFamily::Id3v2
                        && (r.source_field.eq_ignore_ascii_case(desc)
                            || r.source_field.eq_ignore_ascii_case(&raw_key))
                });
                let target = if has_rule {
                    if rules.iter().any(|r| {
                        r.tag_family == TagFamily::Id3v2
                            && r.source_field.eq_ignore_ascii_case(&raw_key)
                    }) {
                        map_source_field(TagFamily::Id3v2, &raw_key, rules)
                    } else {
                        map_source_field(TagFamily::Id3v2, desc, rules)
                    }
                } else {
                    raw_key.to_ascii_uppercase()
                };
                push_extra_unique(tags, &target, content);
            }
            Frame::UnsynchronizedText(uslt) => {
                let content = uslt.content.trim();
                if content.is_empty() {
                    continue;
                }
                let lang = std::str::from_utf8(&uslt.language)
                    .unwrap_or("eng")
                    .to_ascii_uppercase();
                let desc = uslt.description.trim();
                if !desc.is_empty() {
                    push_extra_unique(tags, &format!("UNSYNCEDLYRICS:{lang}:{desc}"), content);
                } else if lang != "ENG" && !lang.trim().is_empty() {
                    push_extra_unique(tags, &format!("UNSYNCEDLYRICS:{lang}"), content);
                } else {
                    push_extra_unique(tags, "LYRICS", content);
                }
            }
            Frame::UserUrl(wxxx) => {
                let url = wxxx.content.trim();
                if url.is_empty() {
                    continue;
                }
                let desc = wxxx.description.trim();
                let key = if desc.is_empty() {
                    "WXXX".to_string()
                } else {
                    format!("WXXX:{}", desc.to_ascii_uppercase())
                };
                push_extra_unique(tags, &key, url);
            }
            Frame::UniqueFileIdentifier(ufid) => {
                let owner = ufid.owner.trim();
                if !owner.is_empty() {
                    let hex_or_txt = match std::str::from_utf8(&ufid.identifier) {
                        Ok(s) if s.chars().all(|c| c.is_ascii_graphic() || c == ' ') => s.to_string(),
                        _ => ufid
                            .identifier
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>(),
                    };
                    push_extra_unique(tags, &format!("UFID:{}", owner.to_ascii_uppercase()), &hex_or_txt);
                }
            }
            Frame::Private(priv_f) => {
                let owner = priv_f.owner.trim();
                if !owner.is_empty() {
                    let preview = format!("({} bytes)", priv_f.private_data.len());
                    push_extra_unique(tags, &format!("PRIV:{}", owner.to_ascii_uppercase()), &preview);
                }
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
                    let info = format!(
                        "{} ({} bytes)",
                        geob.mime_type.as_deref().unwrap_or("application/octet-stream"),
                        geob.data.len()
                    );
                    push_extra_unique(tags, &format!("GEOB:{}", desc.to_ascii_uppercase()), &info);
                }
            }
            Frame::Popularimeter(popm) => {
                let email = popm.email.trim();
                let popm_val = format!("{email}|{}|{}", popm.rating, popm.counter);
                push_extra_unique(tags, "POPULARIMETER", &popm_val);
                if popm.counter > 0 {
                    push_extra_unique(tags, "PLAYCOUNTER", &popm.counter.to_string());
                }
                if popm.rating > 0 && !tags.extra.contains_key("RATING") {
                    push_extra_unique(tags, "RATING", &popm.rating.to_string());
                }
            }
            Frame::Binary(bf) if bf.id().as_str() == "SYLT" => {
                if let Ok(sylt) =
                    SynchronizedTextFrame::parse(&bf.data, ParsingMode::Relaxed, bf.flags())
                {
                    let lines: Vec<String> = sylt
                        .content
                        .iter()
                        .map(|(ms, txt)| {
                            let mins = ms / 60_000;
                            let secs = (ms % 60_000) / 1000;
                            let cs = (ms % 1000) / 10;
                            format!("[{mins:02}:{secs:02}.{cs:02}]{}", txt.trim())
                        })
                        .collect();
                    if !lines.is_empty() {
                        push_extra_unique(tags, "SYNCEDLYRICS", &lines.join("\n"));
                    }
                }
            }
            _ => {}
        }
    }

    generic.pictures().len()
}

fn is_standard_vorbis_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_uppercase().as_str(),
        "TITLE"
            | "ARTIST"
            | "ALBUM"
            | "ALBUMARTIST"
            | "ALBUM ARTIST"
            | "COMPOSER"
            | "DATE"
            | "YEAR"
            | "TRACKNUMBER"
            | "TRACKNUM"
            | "TRACKTOTAL"
            | "TOTALTRACKS"
            | "DISCNUMBER"
            | "DISCTOTAL"
            | "TOTALDISCS"
            | "GENRE"
            | "COMMENT"
            | "METADATA_BLOCK_PICTURE"
            | "COVERART"
    )
}

fn read_vorbis_into(vc: &VorbisComments, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let generic = Tag::from(vc.clone());
    read_generic_tag_into(&generic, Some(TagFamily::Vorbis), rules, tags);

    for (k, v) in vc.items() {
        let trimmed_k = k.trim();
        if trimmed_k.is_empty() || v.trim().is_empty() {
            continue;
        }
        let mapped = map_source_field(TagFamily::Vorbis, trimmed_k, rules);
        let has_rule = rules.iter().any(|r| {
            r.tag_family == TagFamily::Vorbis && r.source_field.eq_ignore_ascii_case(trimmed_k)
        });
        if has_rule {
            apply_field_or_extra(tags, &mapped, vec![v.to_string()]);
            continue;
        }
        if is_standard_vorbis_key(trimmed_k) {
            continue;
        }
        let known = ItemKey::from_key(TagType::VorbisComments, trimmed_k)
            .and_then(item_key_to_extra_name);
        if known.is_none() {
            push_extra_unique(tags, &mapped, v);
        }
    }

    vc.pictures().len()
}

fn is_standard_ape_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_uppercase().as_str(),
        "TITLE"
            | "ARTIST"
            | "ALBUM"
            | "ALBUM ARTIST"
            | "ALBUMARTIST"
            | "COMPOSER"
            | "YEAR"
            | "DATE"
            | "TRACK"
            | "DISC"
            | "GENRE"
            | "COMMENT"
            | "COVER ART (FRONT)"
            | "COVER ART (BACK)"
    )
}

fn read_ape_into(ape: &ApeTag, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let generic = Tag::from(ape.clone());
    read_generic_tag_into(&generic, Some(TagFamily::Ape), rules, tags);

    for item in ape {
        let key = item.key().trim();
        if key.is_empty() {
            continue;
        }
        let Some(txt) = item.value().text().or_else(|| item.value().locator()) else {
            continue;
        };
        let vals: Vec<String> = txt
            .split('\0')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if vals.is_empty() {
            continue;
        }
        let has_rule = rules
            .iter()
            .any(|r| r.tag_family == TagFamily::Ape && r.source_field.eq_ignore_ascii_case(key));
        let mapped = map_source_field(TagFamily::Ape, key, rules);
        if has_rule {
            apply_field_or_extra(tags, &mapped, vals);
            continue;
        }
        if is_standard_ape_key(key) {
            continue;
        }
        let known = ItemKey::from_key(TagType::Ape, key).and_then(item_key_to_extra_name);
        if known.is_none() {
            for v in vals {
                push_extra_unique(tags, &mapped, &v);
            }
        }
    }

    generic.pictures().len()
}


fn read_ilst_into(ilst: &Ilst, rules: &[FieldMappingRule], tags: &mut TagData) -> usize {
    let generic = Tag::from(ilst.clone());
    read_generic_tag_into(&generic, Some(TagFamily::Mp4), rules, tags);

    for atom in ilst {
        let vals: Vec<String> = atom
            .data()
            .filter_map(|d| match d {
                AtomData::UTF8(s) | AtomData::UTF16(s) => {
                    let t = s.trim();
                    (!t.is_empty()).then(|| t.to_string())
                }
                AtomData::SignedInteger(v) => Some(v.to_string()),
                AtomData::UnsignedInteger(v) => Some(v.to_string()),
                AtomData::Bool(b) => Some(if *b { "1" } else { "0" }.to_string()),
                _ => None,
            })
            .collect();
        if vals.is_empty() {
            continue;
        }
        match atom.ident() {
            AtomIdent::Freeform { mean, name } => {
                let name_str = name.as_ref();
                let full = format!("----:{mean}:{name_str}");
                let has_rule = rules.iter().any(|r| {
                    r.tag_family == TagFamily::Mp4
                        && (r.source_field.eq_ignore_ascii_case(name_str)
                            || r.source_field.eq_ignore_ascii_case(&full))
                });
                let mapped = if rules.iter().any(|r| {
                    r.tag_family == TagFamily::Mp4 && r.source_field.eq_ignore_ascii_case(&full)
                }) {
                    map_source_field(TagFamily::Mp4, &full, rules)
                } else {
                    map_source_field(TagFamily::Mp4, name_str, rules)
                };
                if has_rule {
                    apply_field_or_extra(tags, &mapped, vals);
                    continue;
                }
                let known = ItemKey::from_key(TagType::Mp4Ilst, &full)
                    .and_then(item_key_to_extra_name)
                    .or_else(|| {
                        ItemKey::from_key(TagType::Mp4Ilst, name_str)
                            .and_then(item_key_to_extra_name)
                    });
                if known.is_none()
                    && crate::core::model::FieldKey::from_name(name_str).is_none()
                {
                    for v in vals {
                        push_extra_unique(tags, &mapped, &v);
                    }
                }
            }
            AtomIdent::Fourcc(fourcc) => {
                if let Ok(code) = std::str::from_utf8(fourcc.as_slice()) {
                    if let Some(rule) = rules.iter().find(|r| {
                        r.tag_family == TagFamily::Mp4 && r.source_field.eq_ignore_ascii_case(code)
                    }) {
                        apply_field_or_extra(tags, &rule.target_field.to_ascii_uppercase(), vals);
                    } else if let Some(extra_key) = mp4_fourcc_to_extra(code) {
                        for v in vals {
                            push_extra_unique(tags, extra_key, &v);
                        }
                    }
                }
            }
        }
    }

    generic.pictures().len()
}

pub fn read_track(path: &Path, id: u64) -> Result<Track, String> {
    read_track_with_options(path, id, &ReadOptions::default())
}

fn format_system_time(st: std::io::Result<std::time::SystemTime>) -> String {
    let Ok(time) = st else {
        return String::new();
    };
    let Ok(dur) = time.duration_since(std::time::UNIX_EPOCH) else {
        return String::new();
    };
    let secs = dur.as_secs();
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    // Howard Hinnant civil_from_days (UTC)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{min:02}:{sec:02}")
}

fn detect_mpeg_vbr_and_mode(path: &Path) -> (Option<bool>, Option<String>) {
    use std::io::Read;
    let Ok(mut f) = fs::File::open(path) else {
        return (None, None);
    };
    let mut buf = vec![0u8; 65536];
    let Ok(n) = f.read(&mut buf) else {
        return (None, None);
    };
    let slice = &buf[..n];
    let mut pos = 0usize;
    if slice.len() >= 10 && &slice[0..3] == b"ID3" {
        let sz = ((slice[6] as usize & 0x7f) << 21)
            | ((slice[7] as usize & 0x7f) << 14)
            | ((slice[8] as usize & 0x7f) << 7)
            | (slice[9] as usize & 0x7f);
        pos = (10 + sz).min(slice.len());
    }
    let head = &slice[pos..slice.len().min(pos + 4096)];
    let is_vbr = if head.windows(4).any(|w| w == b"Xing" || w == b"VBRI") {
        Some(true)
    } else {
        Some(false)
    };
    let mut mode = None;
    for i in 0..head.len().saturating_sub(4) {
        if head[i] == 0xFF && (head[i + 1] & 0xE0) == 0xE0 {
            let layer = (head[i + 1] >> 1) & 0x03;
            let br_idx = (head[i + 2] >> 4) & 0x0F;
            let sr_idx = (head[i + 2] >> 2) & 0x03;
            if layer != 0 && br_idx != 0x0F && sr_idx != 0x03 {
                let ch_mode = (head[i + 3] >> 6) & 0x03;
                mode = Some(
                    match ch_mode {
                        0 => "Stereo",
                        1 => "Joint Stereo",
                        2 => "Dual Channel",
                        _ => "Mono",
                    }
                    .to_string(),
                );
                break;
            }
        }
    }
    (is_vbr, mode)
}

fn detect_vbr(path: &Path, file_type: FileType) -> Option<bool> {
    match file_type {
        FileType::Flac | FileType::WavPack | FileType::Ape | FileType::Vorbis | FileType::Opus => {
            Some(true)
        }
        FileType::Wav | FileType::Aiff | FileType::Dsf | FileType::Dff => Some(false),
        FileType::Mpeg => detect_mpeg_vbr_and_mode(path).0,
        _ => None,
    }
}

fn detect_channel_mode(path: &Path, file_type: FileType, channels: Option<u8>) -> Option<String> {
    if file_type == FileType::Mpeg
        && let (_, Some(mode)) = detect_mpeg_vbr_and_mode(path)
    {
        return Some(mode);
    }
    match channels {
        Some(1) => Some("Mono".to_string()),
        Some(2) => Some("Stereo".to_string()),
        Some(n) if n > 2 => Some("Multichannel".to_string()),
        _ => None,
    }
}

pub fn read_track_with_options(
    path: &Path,
    id: u64,
    opts: &ReadOptions,
) -> Result<Track, String> {
    let meta = fs::metadata(path).ok();
    let file_size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let file_mod_date = meta
        .as_ref()
        .map(|m| format_system_time(m.modified()))
        .unwrap_or_default();
    let file_create_date = meta
        .as_ref()
        .map(|m| format_system_time(m.created()))
        .unwrap_or_default();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();

    if is_asf_path(path) {
        let (tags, covers, properties) =
            crate::core::asf::read_asf_tags_with_mappings(path, &opts.field_mappings)?;
        let cover_count = covers.len();
        return Ok(Track {
            id,
            path: path.to_path_buf(),
            file_name,
            original_tags: tags.clone(),
            current_tags: tags,
            original_has_cover: cover_count > 0,
            original_cover_count: cover_count,
            cover_edit: CoverEdit::Unchanged { cover_count },
            properties,
            tag_summary: "WMA".to_string(),
            tag_read: "ASF".to_string(),
            file_size_bytes,
            file_mod_date,
            file_create_date,
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        });
    }

    if is_matroska_path(path) {
        let (tags, covers, properties, _chapters) =
            crate::core::matroska::read_matroska_tags_with_mappings(path, &opts.field_mappings)?;
        let cover_count = covers.len();
        return Ok(Track {
            id,
            path: path.to_path_buf(),
            file_name,
            original_tags: tags.clone(),
            current_tags: tags,
            original_has_cover: cover_count > 0,
            original_cover_count: cover_count,
            cover_edit: CoverEdit::Unchanged { cover_count },
            properties,
            tag_summary: "Matroska".to_string(),
            tag_read: "Matroska".to_string(),
            file_size_bytes,
            file_mod_date,
            file_create_date,
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        });
    }

    if crate::core::ape_ext::is_ape_ext_path(path) {
        let (tags, covers, properties, tag_summary, tag_read) =
            crate::core::ape_ext::read_ape_ext_tags(path, &opts.tag_config, &opts.field_mappings)?;
        let cover_count = covers.len();
        return Ok(Track {
            id,
            path: path.to_path_buf(),
            file_name,
            original_tags: tags.clone(),
            current_tags: tags,
            original_has_cover: cover_count > 0,
            original_cover_count: cover_count,
            cover_edit: CoverEdit::Unchanged { cover_count },
            properties,
            tag_summary,
            tag_read,
            file_size_bytes,
            file_mod_date,
            file_create_date,
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        });
    }

    let probe = Probe::open(path)
        .map_err(|e| format!("Failed to open file ({}): {e}", path.display()))?
        .guess_file_type()
        .map_err(|e| format!("Failed to probe file ({}): {e}", path.display()))?;

    let parse_opts = ParseOptions::new();
    let file_type = probe.file_type();
    let mut tags = TagData::default();
    let mut cover_count = 0usize;
    let mut present_types: Vec<&str> = Vec::new();
    let mut tag_read = String::new();
    let tagged_file_opt: Option<TaggedFile>;

    match file_type {
        Some(FileType::Mpeg) => {
            let mut r = probe.into_inner();
            let mpeg = MpegFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP3 ({}): {e}", path.display()))?;
            if mpeg.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if mpeg.ape().is_some() {
                present_types.push("APEv2");
            }
            if mpeg.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = mpeg.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.ape
                && let Some(ape) = mpeg.ape()
            {
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = mpeg.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(mpeg.into());
        }
        Some(FileType::Flac) => {
            let mut r = probe.into_inner();
            let flac = FlacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read FLAC ({}): {e}", path.display()))?;
            if flac.vorbis_comments().is_some() {
                present_types.push("Vorbis");
            }
            if flac.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if let Some(vc) = flac.vorbis_comments() {
                read_vorbis_into(vc, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v2
                && let Some(id3v2) = flac.id3v2()
            {
                read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            }
            cover_count = flac.pictures().len();
            tagged_file_opt = Some(flac.into());
        }
        Some(FileType::Vorbis) => {
            let mut r = probe.into_inner();
            let vf = VorbisFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Vorbis ({}): {e}", path.display()))?;
            present_types.push("Vorbis");
            cover_count = read_vorbis_into(vf.vorbis_comments(), &opts.field_mappings, &mut tags);
            tagged_file_opt = Some(vf.into());
        }
        Some(FileType::Opus) => {
            let mut r = probe.into_inner();
            let of = OpusFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Opus ({}): {e}", path.display()))?;
            present_types.push("Vorbis");
            cover_count = read_vorbis_into(of.vorbis_comments(), &opts.field_mappings, &mut tags);
            tagged_file_opt = Some(of.into());
        }
        Some(FileType::Speex) => {
            let mut r = probe.into_inner();
            let sf = SpeexFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Speex ({}): {e}", path.display()))?;
            present_types.push("Vorbis");
            cover_count = read_vorbis_into(sf.vorbis_comments(), &opts.field_mappings, &mut tags);
            tagged_file_opt = Some(sf.into());
        }
        Some(FileType::Mp4) => {
            let mut r = probe.into_inner();
            let mp4 = Mp4File::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP4 ({}): {e}", path.display()))?;
            if let Some(ilst) = mp4.ilst() {
                present_types.push("MP4");
                cover_count = read_ilst_into(ilst, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(mp4.into());
        }
        Some(FileType::Ape) => {
            let mut r = probe.into_inner();
            let ape_f = ApeFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read APE ({}): {e}", path.display()))?;
            if ape_f.ape().is_some() {
                present_types.push("APEv2");
            }
            if ape_f.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if ape_f.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.ape
                && let Some(ape) = ape_f.ape()
            {
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v2
                && let Some(id3v2) = ape_f.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = ape_f.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(ape_f.into());
        }
        Some(FileType::WavPack) => {
            let mut r = probe.into_inner();
            let wv = WavPackFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read WavPack ({}): {e}", path.display()))?;
            if wv.ape().is_some() {
                present_types.push("APEv2");
            }
            if wv.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.ape
                && let Some(ape) = wv.ape()
            {
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = wv.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(wv.into());
        }
        Some(FileType::Mpc) => {
            let mut r = probe.into_inner();
            let mpc = MpcFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MPC ({}): {e}", path.display()))?;
            if mpc.ape().is_some() {
                present_types.push("APEv2");
            }
            if mpc.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.ape
                && let Some(ape) = mpc.ape()
            {
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = mpc.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(mpc.into());
        }
        Some(FileType::Wav) => {
            let mut r = probe.into_inner();
            let wav = WavFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read WAV ({}): {e}", path.display()))?;
            if wav.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if wav.riff_info().is_some() {
                present_types.push("RIFF");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = wav.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if let Some(riff) = wav.riff_info() {
                let generic = Tag::from(riff.clone());
                read_generic_tag_into(
                    &generic,
                    Some(TagFamily::Riff),
                    &opts.field_mappings,
                    &mut tags,
                );
            }
            tagged_file_opt = Some(wav.into());
        }
        Some(FileType::Aiff) => {
            let mut r = probe.into_inner();
            let aiff = AiffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read AIFF ({}): {e}", path.display()))?;
            if aiff.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if aiff.text_chunks().is_some() {
                present_types.push("AIFF");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = aiff.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if let Some(chunks) = aiff.text_chunks() {
                let generic = Tag::from(chunks.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(aiff.into());
        }
        Some(FileType::Dsf) => {
            let mut r = probe.into_inner();
            let dsf = DsfFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DSF ({}): {e}", path.display()))?;
            if dsf.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = dsf.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(dsf.into());
        }
        Some(FileType::Dff) => {
            let mut r = probe.into_inner();
            let dff = DffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DFF ({}): {e}", path.display()))?;
            if dff.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if dff.text_chunks().is_some() {
                present_types.push("DFF");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = dff.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if let Some(chunks) = dff.text_chunks() {
                let generic = Tag::from(chunks.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(dff.into());
        }
        Some(FileType::Aac) => {
            let mut r = probe.into_inner();
            let aac = AacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read AAC ({}): {e}", path.display()))?;
            if aac.id3v2().is_some() {
                present_types.push("ID3v2");
            }
            if aac.id3v1().is_some() {
                present_types.push("ID3v1");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = aac.id3v2()
            {
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = aac.id3v1()
            {
                let generic = Tag::from(id3v1.clone());
                read_generic_tag_into(&generic, None, &opts.field_mappings, &mut tags);
            }
            tagged_file_opt = Some(aac.into());
        }
        _ => {
            let tf = probe
                .read()
                .map_err(|e| format!("Failed to read tags ({}): {e}", path.display()))?;
            for t in tf.tags() {
                present_types.push(tag_type_label(t.tag_type()));
            }
            if let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) {
                tag_read = tag_type_label(tag.tag_type()).to_string();
                read_generic_tag_into(tag, None, &opts.field_mappings, &mut tags);
                cover_count = tag.pictures().len();
            }
            tagged_file_opt = Some(tf);
        }
    }

    let tf = tagged_file_opt.ok_or_else(|| "Unreadable audio file.".to_string())?;
    let props = tf.properties();
    let properties = AudioProperties {
        duration_secs: props.duration().as_secs(),
        bitrate_kbps: props.audio_bitrate().or_else(|| props.overall_bitrate()),
        sample_rate_hz: props.sample_rate(),
        channels: props.channels(),
        bit_depth: props.bit_depth(),
        is_vbr: detect_vbr(path, tf.file_type()),
        channel_mode: detect_channel_mode(path, tf.file_type(), props.channels()),
        format_name: format_label(tf.file_type()),
    };

    let tag_summary = if present_types.is_empty() {
        "-".to_string()
    } else {
        present_types.join(", ")
    };
    if tag_read.is_empty() && !present_types.is_empty() {
        tag_read = present_types[0].to_string();
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();

    Ok(Track {
        id,
        path: path.to_path_buf(),
        file_name,
        original_tags: tags.clone(),
        current_tags: tags,
        original_has_cover: cover_count > 0,
        original_cover_count: cover_count,
        cover_edit: CoverEdit::Unchanged { cover_count },
        properties,
        tag_summary,
        tag_read,
        file_size_bytes,
        file_mod_date,
        file_create_date,
        subsong_index: None,
        subsong_count: None,
        last_error: None,
    })
}

pub fn read_tracks_with_chapters(
    path: &Path,
    alloc_id: &dyn Fn() -> u64,
    opts: &ReadOptions,
) -> Result<Vec<Track>, String> {
    let base = read_track_with_options(path, alloc_id(), opts)?;
    if !opts.list_chapters_as_files {
        return Ok(vec![base]);
    }

    let chapters = if is_matroska_path(path) {
        crate::core::matroska::read_matroska_tags(path)
            .map(|(_, _, _, ch)| ch)
            .unwrap_or_default()
    } else if is_mp4_path(path) {
        crate::core::matroska::extract_mp4_chapters(path)
    } else {
        Vec::new()
    };

    if chapters.is_empty() {
        return Ok(vec![base]);
    }

    let total_secs = base.properties.duration_secs;
    let count = chapters.len() as u32;
    let mut out = Vec::with_capacity(chapters.len());
    for (idx, ch) in chapters.iter().enumerate() {
        let mut tr = base.clone();
        if idx > 0 {
            tr.id = alloc_id();
        }
        tr.subsong_index = Some((idx + 1) as u32);
        tr.subsong_count = Some(count);
        let end_ms = ch
            .end_ms
            .or_else(|| chapters.get(idx + 1).map(|next| next.start_ms))
            .unwrap_or(total_secs.saturating_mul(1000));
        if end_ms >= ch.start_ms {
            tr.properties.duration_secs = (end_ms - ch.start_ms) / 1000;
        }
        if !ch.title.trim().is_empty() {
            tr.current_tags.title = ch.title.trim().to_string();
            tr.original_tags.title = tr.current_tags.title.clone();
        }
        let track_str = (idx + 1).to_string();
        tr.current_tags.track = track_str.clone();
        tr.original_tags.track = track_str;
        out.push(tr);
    }

    Ok(out)
}

pub fn read_covers_from_disk(path: &Path) -> Result<Vec<CoverArt>, String> {
    if is_asf_path(path) {
        let (_, mut covers, _) = crate::core::asf::read_asf_tags(path)?;
        covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
        return Ok(covers);
    }
    if is_matroska_path(path) {
        let (_, mut covers, _, _) = crate::core::matroska::read_matroska_tags(path)?;
        covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
        return Ok(covers);
    }
    if crate::core::ape_ext::is_ape_ext_path(path) {
        let (_, mut covers, _, _, _) =
            crate::core::ape_ext::read_ape_ext_tags(path, &TagConfig::default(), &[])?;
        covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
        return Ok(covers);
    }

    let tagged_file = Probe::open(path)
        .map_err(|e| format!("Failed to open cover ({}): {e}", path.display()))?
        .read()
        .map_err(|e| format!("Failed to read cover ({}): {e}", path.display()))?;

    let Some(tag) = tagged_file.primary_tag().or_else(|| tagged_file.first_tag()) else {
        return Ok(Vec::new());
    };

    let mut covers: Vec<CoverArt> = tag
        .pictures()
        .iter()
        .map(|p| {
            let mime = p
                .mime_type()
                .map(|m| m.as_str().to_string())
                .unwrap_or_else(|| "image/jpeg".to_string());
            let desc = p.description().unwrap_or("").to_string();
            CoverArt::from_bytes_full(
                CoverKind::from_lofty(p.pic_type()),
                mime,
                desc,
                p.data().to_vec(),
            )
        })
        .collect();

    // Put front cover first for intuitive display.
    covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
    Ok(covers)
}

pub fn read_cover_from_disk(path: &Path) -> Result<Option<CoverArt>, String> {
    Ok(read_covers_from_disk(path)?.into_iter().next())
}

