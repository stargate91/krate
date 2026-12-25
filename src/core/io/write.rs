use std::fs::{self, OpenOptions};
use std::path::Path;

use lofty::TextEncoding;
use lofty::aac::AacFile;
use lofty::ape::ApeFile;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::dsf::DsfFile;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::iff::aiff::{AiffFile, AiffTextChunks};
use lofty::iff::dff::DffFile;
use lofty::iff::wav::{RiffInfoList, WavFile};
use lofty::mp4::Mp4File;
use lofty::mpeg::MpegFile;
use lofty::musepack::MpcFile;
use lofty::ogg::{OggPictureStorage, OpusFile, SpeexFile, VorbisFile};
use lofty::picture::{MimeType, Picture};
use lofty::probe::Probe;
use lofty::tag::{Tag, TagType};
use lofty::wavpack::WavPackFile;

use super::ape::build_updated_ape;
use super::ape_ext::{is_ape_ext_path, save_ape_ext_tags, strip_ape_ext_tags};
use super::asf::{save_asf_tags, save_asf_tags_with_mappings};
use super::covers::cover_kind_to_lofty;
use super::formats::{is_asf_path, is_matroska_path};
use super::generic::populate_generic_tag;
use super::id3v1::populate_id3v1;
use super::id3v2::build_updated_id3v2;
use super::matroska::{save_matroska_tags, save_matroska_tags_with_mappings};
use super::mp4::build_updated_ilst;
use super::vorbis::build_updated_vorbis;
use crate::core::model::{CoverEdit, TagData, Track};
use crate::core::settings::{FieldMappingRule, Id3v2Encoding, TagConfig, TagFamily};

fn with_preserved_mtime(
    path: &Path,
    preserve_mtime: bool,
    write_op: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let orig_mtime = if preserve_mtime {
        match fs::metadata(path).and_then(|m| m.modified()) {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed to read original mtime before save");
                None
            }
        }
    } else {
        None
    };
    write_op()?;
    if let Some(mtime) = orig_mtime {
        match OpenOptions::new().write(true).open(path) {
            Ok(f) => {
                if let Err(e) = f.set_modified(mtime) {
                    tracing::warn!(path = %path.display(), error = %e, "Failed to restore preserved mtime after save");
                }
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "Failed to reopen file to restore mtime");
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct SaveOptions {
    pub remove_others: bool,
    pub tag_config: TagConfig,
    pub preserve_mtime: bool,
    pub field_mappings: Vec<FieldMappingRule>,
}

impl SaveOptions {
    pub fn effective_id3v2_encoding(&self) -> Id3v2Encoding {
        self.tag_config.id3v2_encoding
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

pub fn save_track_with_options(track: &Track, opts: SaveOptions) -> Result<(), String> {
    with_preserved_mtime(&track.path, opts.preserve_mtime, || {
        save_track_inner(track, &opts)
    })
}

fn save_track_inner(track: &Track, opts: &SaveOptions) -> Result<(), String> {
    if is_asf_path(&track.path) {
        return save_asf_tags_with_mappings(
            &track.path,
            &track.current_tags,
            &track.cover_edit,
            &opts.field_mappings,
        );
    }

    if is_matroska_path(&track.path) {
        return save_matroska_tags_with_mappings(
            &track.path,
            &track.current_tags,
            &track.cover_edit,
            &opts.field_mappings,
        );
    }

    if is_ape_ext_path(&track.path) {
        return save_ape_ext_tags(
            &track.path,
            &track.current_tags,
            &track.cover_edit,
            &opts.tag_config,
            &opts.field_mappings,
        );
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
                let updated = build_updated_id3v2(existing, track, opts)?;
                mpeg.set_id3v2(updated);
            }

            if opts.tag_config.remove.id3v1
                || (opts.remove_others && opts.tag_config.write.id3v2 && !opts.tag_config.write.id3v1)
            {
                mpeg.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = mpeg.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                mpeg.set_id3v1(v1);
            }

            if opts.tag_config.remove.ape
                || (opts.remove_others && opts.tag_config.write.id3v2 && !opts.tag_config.write.ape)
            {
                mpeg.remove_ape();
            } else if opts.tag_config.write.ape {
                let existing = mpeg.ape().cloned();
                let updated = build_updated_ape(existing, track, opts)?;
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
            let updated = build_updated_vorbis(existing, track, opts, false)?;
            flac.set_vorbis_comments(updated);

            if let CoverEdit::Modified(covers) = &track.cover_edit {
                flac.remove_pictures();
                for art in covers {
                    let mut builder = Picture::unchecked(art.data.as_ref().clone())
                        .pic_type(cover_kind_to_lofty(art.pic_type))
                        .mime_type(MimeType::from_str(&art.mime_type));
                    if !art.description.is_empty() {
                        builder = builder.description(art.description.clone());
                    }
                    flac.insert_picture(builder.build(), None)
                        .map_err(|e| format!("Failed to insert FLAC cover picture: {e}"))?;
                }
            }

            flac.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save FLAC ({}): {e}", track.path.display()))?;
            if opts.tag_config.remove.id3v2 || opts.remove_others {
                TagType::Id3v2
                    .remove_from_path(&track.path, write_opts)
                    .map_err(|e| format!("Failed removing ID3v2 from FLAC ({}): {e}", track.path.display()))?;
            }
        }
        Some(FileType::Vorbis) => {
            let mut r = probe.into_inner();
            let mut vf = VorbisFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Vorbis before save: {e}"))?;
            drop(r);

            let existing = vf.vorbis_comments().clone();
            let updated = build_updated_vorbis(Some(existing), track, opts, true)?;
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
            let updated = build_updated_vorbis(Some(existing), track, opts, true)?;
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
            let updated = build_updated_vorbis(Some(existing), track, opts, true)?;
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
            let updated = build_updated_ilst(existing, track, opts)?;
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
                let updated = build_updated_ape(existing, track, opts)?;
                ape_f.set_ape(updated);
            }
            if opts.tag_config.remove.id3v1 || opts.remove_others {
                ape_f.remove_id3v1();
            } else if opts.tag_config.write.id3v1 {
                let mut v1 = ape_f.id3v1().cloned().unwrap_or_default();
                populate_id3v1(&mut v1, track);
                ape_f.set_id3v1(v1);
            }

            ape_f
                .save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save APE ({}): {e}", track.path.display()))?;
        }
        Some(FileType::WavPack) => {
            let mut r = probe.into_inner();
            let mut wv = WavPackFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read WavPack before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.ape {
                wv.remove_ape();
            } else if opts.tag_config.write.ape || !opts.tag_config.write.id3v1 {
                let existing = wv.ape().cloned();
                let updated = build_updated_ape(existing, track, opts)?;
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
            } else if opts.tag_config.write.ape || !opts.tag_config.write.id3v1 {
                let existing = mpc.ape().cloned();
                let updated = build_updated_ape(existing, track, opts)?;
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
                let updated = build_updated_id3v2(existing, track, opts)?;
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
                let unmapped = populate_generic_tag(
                    &mut riff_tag,
                    track,
                    Some(TagFamily::Riff),
                    &opts.field_mappings,
                    false,
                )?;
                for (k, vals) in unmapped {
                    if vals.iter().any(|v| !v.trim().is_empty()) {
                        tracing::warn!(path = %track.path.display(), field = %k, "Skipping unsupported custom field in WAV RIFF INFO");
                    }
                }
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
                let updated = build_updated_id3v2(existing, track, opts)?;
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
                let unmapped = populate_generic_tag(
                    &mut text_tag,
                    track,
                    None,
                    &opts.field_mappings,
                    false,
                )?;
                for (k, vals) in unmapped {
                    if vals.iter().any(|v| !v.trim().is_empty()) {
                        tracing::warn!(path = %track.path.display(), field = %k, "Skipping unsupported custom field in AIFF text chunks");
                    }
                }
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

            if opts.tag_config.remove.id3v2 {
                dsf.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = dsf.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, opts)?;
                dsf.set_id3v2(updated);
            }
            dsf.save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save DSF ({}): {e}", track.path.display()))?;
        }
        Some(FileType::Dff) => {
            let mut r = probe.into_inner();
            let mut dff = DffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DFF before save: {e}"))?;
            drop(r);

            if opts.tag_config.remove.id3v2 {
                dff.remove_id3v2();
            } else if opts.tag_config.write.id3v2 {
                let existing = dff.id3v2().cloned();
                let updated = build_updated_id3v2(existing, track, opts)?;
                dff.set_id3v2(updated);
            }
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
                let updated = build_updated_id3v2(existing, track, opts)?;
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
            let unmapped = populate_generic_tag(tag, track, None, &opts.field_mappings, true)?;
            for (k, vals) in unmapped {
                if vals.iter().any(|v| !v.trim().is_empty()) {
                    tracing::warn!(path = %track.path.display(), field = %k, "Skipping unsupported custom field in generic tag");
                }
            }
            tagged_file
                .save_to_path(&track.path, write_opts)
                .map_err(|e| format!("Failed to save file ({}): {e}", track.path.display()))?;
        }
    }

    Ok(())
}

pub fn strip_all_tags_from_path(path: &Path) -> Result<String, String> {
    if is_asf_path(path) {
        save_asf_tags(
            path,
            &TagData::default(),
            &CoverEdit::Modified(Vec::new()),
        )?;
        return Ok("-".to_string());
    }
    if is_matroska_path(path) {
        save_matroska_tags(
            path,
            &TagData::default(),
            &CoverEdit::Modified(Vec::new()),
        )?;
        return Ok("-".to_string());
    }
    if is_ape_ext_path(path) {
        strip_ape_ext_tags(path)?;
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
