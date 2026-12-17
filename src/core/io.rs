use std::fs;
use std::path::{Path, PathBuf};

use lofty::config::WriteOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::items::Timestamp;
use lofty::tag::{Accessor, ItemKey, Tag};

use crate::core::model::{AudioProperties, CoverArt, CoverEdit, TagData, Track};

const SUPPORTED_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "opus", "m4a", "mp4", "aac", "wav", "aiff", "aif", "wma", "wv",
    "mpc", "ape", "spx",
];

pub fn is_supported_audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| SUPPORTED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn format_label(ft: FileType) -> String {
    match ft {
        FileType::Aac => "AAC",
        FileType::Aiff => "AIFF",
        FileType::Ape => "APE",
        FileType::Flac => "FLAC",
        FileType::Mpeg => "MP3",
        FileType::Mp4 => "MP4/M4A",
        FileType::Mpc => "MPC",
        FileType::Opus => "Opus",
        FileType::Vorbis => "Ogg Vorbis",
        FileType::Speex => "Speex",
        FileType::Wav => "WAV",
        FileType::WavPack => "WavPack",
        _ => "Audio",
    }
    .to_string()
}

pub fn read_track(path: &Path, id: u64) -> Result<Track, String> {
    let file_size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let tagged_file = Probe::open(path)
        .map_err(|e| format!("Fájl megnyitási hiba ({}): {e}", path.display()))?
        .read()
        .map_err(|e| format!("Tag olvasási hiba ({}): {e}", path.display()))?;

    let props = tagged_file.properties();
    let properties = AudioProperties {
        duration_secs: props.duration().as_secs(),
        bitrate_kbps: props.audio_bitrate().or_else(|| props.overall_bitrate()),
        sample_rate_hz: props.sample_rate(),
        channels: props.channels(),
        format_name: format_label(tagged_file.file_type()),
    };

    let tag = tagged_file.primary_tag().or_else(|| tagged_file.first_tag());
    let mut tags = TagData::default();
    let mut has_cover = false;

    if let Some(tag) = tag {
        tags.title = tag.title().map(|s| s.into_owned()).unwrap_or_default();
        tags.artist = tag.artist().map(|s| s.into_owned()).unwrap_or_default();
        tags.album = tag.album().map(|s| s.into_owned()).unwrap_or_default();
        tags.album_artist = tag
            .get_string(ItemKey::AlbumArtist)
            .map(str::to_owned)
            .unwrap_or_default();
        tags.year = tag
            .date()
            .map(|d| d.year.to_string())
            .or_else(|| {
                tag.get_string(ItemKey::RecordingDate)
                    .or_else(|| tag.get_string(ItemKey::Year))
                    .map(|s| s.chars().take(4).collect())
            })
            .unwrap_or_default();
        tags.track = tag.track().map(|n| n.to_string()).unwrap_or_default();
        tags.track_total = tag.track_total().map(|n| n.to_string()).unwrap_or_default();
        tags.disc = tag.disk().map(|n| n.to_string()).unwrap_or_default();
        tags.disc_total = tag.disk_total().map(|n| n.to_string()).unwrap_or_default();
        tags.genre = tag.genre().map(|s| s.into_owned()).unwrap_or_default();
        tags.comment = tag.comment().map(|s| s.into_owned()).unwrap_or_default();
        has_cover = !tag.pictures().is_empty();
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
        original_has_cover: has_cover,
        cover_edit: CoverEdit::Unchanged { has_cover },
        properties,
        file_size_bytes,
        last_error: None,
    })
}

pub fn read_cover_from_disk(path: &Path) -> Result<Option<CoverArt>, String> {
    let tagged_file = Probe::open(path)
        .map_err(|e| format!("Borító megnyitási hiba: {e}"))?
        .read()
        .map_err(|e| format!("Borító olvasási hiba: {e}"))?;

    let Some(tag) = tagged_file.primary_tag().or_else(|| tagged_file.first_tag()) else {
        return Ok(None);
    };

    let pic = tag
        .get_picture_type(PictureType::CoverFront)
        .or_else(|| tag.pictures().first());

    Ok(pic.map(|p| {
        let mime = p
            .mime_type()
            .map(|m| m.as_str().to_string())
            .unwrap_or_else(|| "image/jpeg".to_string());
        CoverArt::from_bytes(mime, p.data().to_vec())
    }))
}

pub fn load_cover_from_image_file(path: &Path) -> Result<CoverArt, String> {
    let bytes = fs::read(path).map_err(|e| format!("Kép olvasási hiba: {e}"))?;
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };

    // Validate image decodes cleanly before embedding.
    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("Érvénytelen vagy nem támogatott képfájl: {e}"))?;

    Ok(CoverArt {
        mime_type: mime.to_string(),
        data: std::sync::Arc::new(bytes),
        width: Some(img.width()),
        height: Some(img.height()),
    })
}

fn apply_string_field(
    tag: &mut Tag,
    value: &str,
    set: impl FnOnce(&mut Tag, String),
    remove: impl FnOnce(&mut Tag),
) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        remove(tag);
    } else {
        set(tag, trimmed.to_string());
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
        .map_err(|_| format!("Érvénytelen számérték: '{trimmed}'"))
}

pub fn save_track(track: &Track) -> Result<(), String> {
    save_track_with_options(track, false)
}

pub fn save_track_with_options(track: &Track, use_id3v23: bool) -> Result<(), String> {
    let mut tagged_file = Probe::open(&track.path)
        .map_err(|e| format!("Mentés előtti megnyitási hiba: {e}"))?
        .read()
        .map_err(|e| format!("Mentés előtti olvasási hiba: {e}"))?;

    let primary_type = tagged_file.primary_tag_type();
    if tagged_file.tag(primary_type).is_none() {
        tagged_file.insert_tag(Tag::new(primary_type));
    }

    let tag = tagged_file
        .tag_mut(primary_type)
        .ok_or_else(|| "Nem sikerült taget létrehozni a fájlhoz.".to_string())?;

    let tags = &track.current_tags;

    apply_string_field(tag, &tags.title, |t, v| t.set_title(v), |t| t.remove_title());
    apply_string_field(tag, &tags.artist, |t, v| t.set_artist(v), |t| t.remove_artist());
    apply_string_field(tag, &tags.album, |t, v| t.set_album(v), |t| t.remove_album());
    apply_string_field(
        tag,
        &tags.album_artist,
        |t, v| {
            t.insert_text(ItemKey::AlbumArtist, v);
        },
        |t| t.remove_key(ItemKey::AlbumArtist),
    );
    apply_string_field(tag, &tags.genre, |t, v| t.set_genre(v), |t| t.remove_genre());
    apply_string_field(tag, &tags.comment, |t, v| t.set_comment(v), |t| t.remove_comment());

    // Year / Date
    let year_trimmed = tags.year.trim();
    if year_trimmed.is_empty() {
        tag.remove_date();
        tag.remove_key(ItemKey::Year);
        tag.remove_key(ItemKey::RecordingDate);
    } else if let Ok(year_num) = year_trimmed.parse::<u16>() {
        tag.set_date(Timestamp {
            year: year_num,
            ..Timestamp::default()
        });
    } else {
        tag.insert_text(ItemKey::RecordingDate, year_trimmed.to_string());
    }

    // Track & Disc numbers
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

    // Cover art updates (only touch if user modified cover)
    match &track.cover_edit {
        CoverEdit::Unchanged { .. } => {}
        CoverEdit::Modified(None) => {
            while !tag.pictures().is_empty() {
                tag.remove_picture(0);
            }
        }
        CoverEdit::Modified(Some(art)) => {
            tag.remove_picture_type(PictureType::CoverFront);
            let picture = Picture::unchecked(art.data.as_ref().clone())
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::from_str(&art.mime_type))
                .build();
            tag.push_picture(picture);
        }
    }

    let write_opts = WriteOptions::new().use_id3v23(use_id3v23);
    tagged_file
        .save_to_path(&track.path, write_opts)
        .map_err(|e| format!("Fájl mentési hiba ({}): {e}", track.path.display()))?;

    Ok(())
}

pub fn rename_track_file(old_path: &Path, new_file_name: &str) -> Result<PathBuf, String> {
    let trimmed = new_file_name.trim();
    if trimmed.is_empty() {
        return Err("Az új fájlnév nem lehet üres.".to_string());
    }
    let parent = old_path
        .parent()
        .ok_or_else(|| "Nincs szülő könyvtár.".to_string())?;
    let target = parent.join(trimmed);
    if target == old_path {
        return Ok(old_path.to_path_buf());
    }
    if target.exists() {
        return Err(format!("A célfájl már létezik: {}", target.display()));
    }
    if let Some(target_parent) = target.parent()
        && !target_parent.exists()
    {
        fs::create_dir_all(target_parent)
            .map_err(|e| format!("Könyvtár létrehozási hiba: {e}"))?;
    }
    fs::rename(old_path, &target).map_err(|e| format!("Átnevezési hiba: {e}"))?;
    Ok(target)
}
