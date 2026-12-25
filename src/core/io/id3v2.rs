use std::borrow::Cow;

use lofty::TextEncoding;
use lofty::config::{ParsingMode, WriteOptions};
use lofty::id3::v2::{
    BinaryFrame, CommentFrame, ExtendedTextFrame, ExtendedUrlFrame, Frame, FrameId,
    GeneralEncapsulatedObject, Id3v2Tag, PopularimeterFrame, SyncTextContentType,
    SynchronizedTextFrame, TimestampFormat, UniqueFileIdentifierFrame, UnsynchronizedTextFrame,
};
use lofty::tag::{Tag, TagType};

use super::generic::{populate_generic_tag, read_generic_tag_into};
use super::mapping::{apply_field_or_extra, map_source_field, push_extra_unique};
use super::write::SaveOptions;
use crate::core::model::{TagData, Track};
use crate::core::settings::{FieldMappingRule, TagFamily};

pub(super) fn read_id3v2_into(
    id3v2: &Id3v2Tag,
    rules: &[FieldMappingRule],
    tags: &mut TagData,
) -> usize {
    let mut pic_count = 0usize;
    for frame in id3v2.iter() {
        if matches!(frame, Frame::Picture(_)) {
            pic_count += 1;
        }
    }
    let generic = if pic_count == 0 {
        Tag::from(id3v2.clone())
    } else {
        let mut stripped = Id3v2Tag::new();
        for frame in id3v2.iter() {
            if !matches!(frame, Frame::Picture(_)) {
                let _ = stripped.insert(frame.clone());
            }
        }
        Tag::from(stripped)
    };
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
                let lang = std::str::from_utf8(&cf.language)
                    .unwrap_or("eng")
                    .to_ascii_uppercase();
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
                        Ok(s) if s.chars().all(|c| c.is_ascii_graphic() || c == ' ') => {
                            s.to_string()
                        }
                        _ => ufid
                            .identifier
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>(),
                    };
                    push_extra_unique(
                        tags,
                        &format!("UFID:{}", owner.to_ascii_uppercase()),
                        &hex_or_txt,
                    );
                }
            }
            Frame::Private(priv_f) => {
                let owner = priv_f.owner.trim();
                if !owner.is_empty() {
                    let preview = format!("({} bytes)", priv_f.private_data.len());
                    push_extra_unique(
                        tags,
                        &format!("PRIV:{}", owner.to_ascii_uppercase()),
                        &preview,
                    );
                }
            }
            Frame::Binary(bf) if bf.id().as_str() == "GEOB" => {
                match GeneralEncapsulatedObject::parse(&bf.data, ParsingMode::Relaxed, bf.flags()) {
                    Ok(geob) => {
                        let desc = geob
                            .descriptor
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .or(geob.file_name.as_deref())
                            .unwrap_or("OBJECT");
                        let info = format!(
                            "{} ({} bytes)",
                            geob.mime_type
                                .as_deref()
                                .unwrap_or("application/octet-stream"),
                            geob.data.len()
                        );
                        push_extra_unique(tags, &format!("GEOB:{}", desc.to_ascii_uppercase()), &info);
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, len = bf.data.len(), "Skipping malformed ID3v2 GEOB frame");
                    }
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
                match SynchronizedTextFrame::parse(&bf.data, ParsingMode::Relaxed, bf.flags()) {
                    Ok(sylt) => {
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
                    Err(e) => {
                        tracing::warn!(error = %e, len = bf.data.len(), "Skipping malformed ID3v2 SYLT frame");
                    }
                }
            }
            _ => {}
        }
    }

    pic_count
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

fn parse_lang_and_desc(
    spec: &str,
    default_lang: [u8; 3],
    skip_eng_bare: bool,
) -> ([u8; 3], String) {
    if let Some((l_part, d_part)) = spec.split_once(':')
        && l_part.len() == 3
        && l_part.bytes().all(|b| b.is_ascii_alphabetic())
    {
        let lb = l_part.to_ascii_lowercase();
        let b = lb.as_bytes();
        ([b[0], b[1], b[2]], d_part.trim().to_string())
    } else if spec.len() == 3
        && spec.bytes().all(|b| b.is_ascii_alphabetic())
        && (!skip_eng_bare || !spec.eq_ignore_ascii_case("ENG"))
    {
        let lb = spec.to_ascii_lowercase();
        let b = lb.as_bytes();
        ([b[0], b[1], b[2]], String::new())
    } else {
        (default_lang, spec.trim().to_string())
    }
}

fn retain_frames(
    id3v2: Id3v2Tag,
    keep_pred: impl Fn(&Frame<'static>) -> bool,
) -> Id3v2Tag {
    let kept: Vec<Frame<'static>> = id3v2.into_iter().filter(|f| keep_pred(f)).collect();
    let mut rebuilt = Id3v2Tag::new();
    for f in kept {
        let _ = rebuilt.insert(f);
    }
    rebuilt
}

pub(super) fn build_updated_id3v2(
    existing: Option<Id3v2Tag>,
    track: &Track,
    opts: &SaveOptions,
) -> Result<Id3v2Tag, String> {
    let mut tag = existing.map(Tag::from).unwrap_or_else(|| Tag::new(TagType::Id3v2));
    let custom =
        populate_generic_tag(&mut tag, track, Some(TagFamily::Id3v2), &opts.field_mappings, true)?;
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
        id3v2 = retain_frames(id3v2, |f| match f {
            Frame::UniqueFileIdentifier(u) => {
                let k = format!("UFID:{}", u.owner.trim().to_ascii_uppercase());
                !removed_raw_keys.contains(&k)
            }
            Frame::Private(p) => {
                let k = format!("PRIV:{}", p.owner.trim().to_ascii_uppercase());
                !removed_raw_keys.contains(&k)
            }
            Frame::Binary(bf) if bf.id().as_str() == "GEOB" => {
                match GeneralEncapsulatedObject::parse(&bf.data, ParsingMode::Relaxed, bf.flags()) {
                    Ok(geob) => {
                        let desc = geob
                            .descriptor
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .or(geob.file_name.as_deref())
                            .unwrap_or("OBJECT");
                        let k = format!("GEOB:{}", desc.to_ascii_uppercase());
                        !removed_raw_keys.contains(&k)
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "Keeping unparseable ID3v2 GEOB frame during cleanup");
                        true
                    }
                }
            }
            _ => true,
        });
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
            let cleaned: Vec<&str> = vals
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            if cleaned.is_empty() {
                continue;
            }
            let key_upper = raw_key.to_ascii_uppercase();

            if let Some(comm_spec) = key_upper.strip_prefix("COMMENT:") {
                let (lang, target_desc) = parse_lang_and_desc(comm_spec, default_lang, true);
                id3v2 = retain_frames(id3v2, |f| {
                    !matches!(f, Frame::Comment(cf) if cf.description.eq_ignore_ascii_case(&target_desc) && cf.language == lang)
                });
                let _ = id3v2.insert(Frame::Comment(CommentFrame::new(
                    enc,
                    lang,
                    Cow::Owned(target_desc),
                    Cow::Owned(cleaned.join("\0")),
                )));
                continue;
            }

            if key_upper == "WXXX" || key_upper.starts_with("WXXX:") {
                let target_desc = key_upper
                    .strip_prefix("WXXX:")
                    .unwrap_or("")
                    .trim()
                    .to_string();
                id3v2 = retain_frames(id3v2, |f| {
                    !matches!(f, Frame::UserUrl(uf) if uf.description.eq_ignore_ascii_case(&target_desc))
                });
                let _ = id3v2.insert(Frame::UserUrl(ExtendedUrlFrame::new(
                    enc,
                    Cow::Owned(target_desc),
                    Cow::Owned(cleaned[0].to_string()),
                )));
                continue;
            }

            if let Some(uslt_spec) = key_upper.strip_prefix("UNSYNCEDLYRICS:") {
                let (lang, target_desc) = parse_lang_and_desc(uslt_spec, default_lang, false);
                id3v2 = retain_frames(id3v2, |f| {
                    !matches!(f, Frame::UnsynchronizedText(uf) if uf.description.eq_ignore_ascii_case(&target_desc) && uf.language == lang)
                });
                let _ = id3v2.insert(Frame::UnsynchronizedText(UnsynchronizedTextFrame::new(
                    enc,
                    lang,
                    Cow::Owned(target_desc),
                    Cow::Owned(cleaned.join("\n")),
                )));
                continue;
            }

            if key_upper.starts_with("UFID:") {
                let owner = raw_key.split_once(':').map(|(_, o)| o.trim()).unwrap_or("");
                if !owner.is_empty() {
                    id3v2 = retain_frames(id3v2, |f| {
                        !matches!(f, Frame::UniqueFileIdentifier(u) if u.owner.eq_ignore_ascii_case(owner))
                    });
                    let _ = id3v2.insert(Frame::UniqueFileIdentifier(
                        UniqueFileIdentifierFrame::new(
                            Cow::Owned(owner.to_string()),
                            Cow::Owned(cleaned[0].as_bytes().to_vec()),
                        ),
                    ));
                }
                continue;
            }

            if key_upper.starts_with("PRIV:") || key_upper.starts_with("GEOB:") {
                continue;
            }

            if key_upper == "POPULARIMETER" || key_upper == "POPM" {
                let parts: Vec<&str> = cleaned[0].split('|').collect();
                let parse_rating = |s: &str| -> Result<u8, String> {
                    s.trim()
                        .parse::<u8>()
                        .map_err(|e| format!("Invalid POPM rating '{}': {e}", s.trim()))
                };
                let parse_counter = |s: &str| -> Result<u64, String> {
                    s.trim()
                        .parse::<u64>()
                        .map_err(|e| format!("Invalid POPM counter '{}': {e}", s.trim()))
                };
                let (email, rating, counter) = if parts.len() >= 3 {
                    (
                        parts[0].trim().to_string(),
                        parse_rating(parts[1])?,
                        parse_counter(parts[2])?,
                    )
                } else if parts.len() == 2 {
                    (
                        parts[0].trim().to_string(),
                        parse_rating(parts[1])?,
                        playcounter_override.unwrap_or(0),
                    )
                } else {
                    (
                        String::new(),
                        parse_rating(cleaned[0])?,
                        playcounter_override.unwrap_or(0),
                    )
                };
                id3v2 = retain_frames(id3v2, |f| {
                    !matches!(f, Frame::Popularimeter(p) if p.email.eq_ignore_ascii_case(&email))
                });
                let _ = id3v2.insert(Frame::Popularimeter(PopularimeterFrame::new(
                    email, rating, counter,
                )));
                continue;
            }

            if key_upper == "PLAYCOUNTER" {
                // Skip generating TXXX:PLAYCOUNTER if POPULARIMETER was already set, or update POPM counter.
                if !custom
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("POPULARIMETER") || k.eq_ignore_ascii_case("POPM"))
                {
                    let cnt = cleaned[0]
                        .parse::<u64>()
                        .map_err(|e| format!("Invalid PLAYCOUNTER '{}': {e}", cleaned[0]))?;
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
                    .filter_map(|line| match parse_lrc_line_to_ms(line) {
                        Some(item) => Some(item),
                        None => {
                            if !line.trim().is_empty() {
                                tracing::warn!(line = %line, "Skipping unparseable LRC line for ID3v2 SYLT");
                            }
                            None
                        }
                    })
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
                    match sylt.as_bytes(write_opts) {
                        Ok(bytes) => {
                            id3v2 = retain_frames(id3v2, |f| {
                                !matches!(f, Frame::Binary(bf) if bf.id().as_str() == "SYLT")
                            });
                            let _ = id3v2.insert(Frame::Binary(BinaryFrame::new(
                                FrameId::Valid(Cow::Borrowed("SYLT")),
                                bytes,
                            )));
                            continue;
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "Failed encoding ID3v2 SYLT frame; falling back to TXXX:SYNCEDLYRICS");
                        }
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
