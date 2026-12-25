use std::fs;
use std::path::Path;

use lofty::aac::AacFile;
use lofty::ape::ApeFile;
use lofty::config::ParseOptions;
use lofty::dsf::DsfFile;
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::flac::FlacFile;
use lofty::iff::aiff::AiffFile;
use lofty::iff::dff::DffFile;
use lofty::iff::wav::WavFile;
use lofty::mp4::Mp4File;
use lofty::mpeg::MpegFile;
use lofty::musepack::MpcFile;
use lofty::ogg::{OggPictureStorage, OpusFile, SpeexFile, VorbisFile};
use lofty::probe::Probe;
use lofty::tag::Tag;
use lofty::wavpack::WavPackFile;

use super::ape::read_ape_into;
use super::ape_ext::{is_ape_ext_path, read_ape_ext_tags_scan};
use super::asf::read_asf_tags_scan;
use super::audio_props::detect_vbr_and_channel_mode;
use super::covers::pictures_to_cover_arts;
use super::formats::{format_label, is_asf_path, is_matroska_path, tag_type_label};
use super::generic::read_generic_tag_into;
use super::id3v2::read_id3v2_into;
use super::matroska::read_matroska_tags_scan;
use super::mp4::read_ilst_into;
use super::vorbis::read_vorbis_into;
use crate::core::date::format_system_time;
use crate::core::model::{AudioProperties, CoverArt, CoverEdit, CoverKind, TagData, Track};
use crate::core::settings::{FieldMappingRule, TagConfig};

struct FileMeta {
    file_name: String,
    file_size_bytes: u64,
    file_mod_date: String,
    file_create_date: String,
}

impl FileMeta {
    fn from_path(path: &Path) -> Self {
        let meta = match fs::metadata(path) {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::debug!(path = %path.display(), error = %e, "Failed to read file metadata");
                None
            }
        };
        Self {
            file_size_bytes: meta.as_ref().map(|m| m.len()).unwrap_or(0),
            file_mod_date: meta
                .as_ref()
                .map(|m| format_system_time(m.modified()))
                .unwrap_or_default(),
            file_create_date: meta
                .as_ref()
                .map(|m| format_system_time(m.created()))
                .unwrap_or_default(),
            file_name: path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string(),
        }
    }

    fn into_track(
        self,
        id: u64,
        path: &Path,
        tags: TagData,
        cover_count: usize,
        properties: AudioProperties,
        (tag_summary, tag_read): (String, String),
    ) -> Track {
        Track {
            id,
            path: path.to_path_buf(),
            file_name: self.file_name,
            original_tags: tags.clone(),
            current_tags: tags,
            original_has_cover: cover_count > 0,
            original_cover_count: cover_count,
            cover_edit: CoverEdit::Unchanged { cover_count },
            properties,
            tag_summary,
            tag_read,
            file_size_bytes: self.file_size_bytes,
            file_mod_date: self.file_mod_date,
            file_create_date: self.file_create_date,
            subsong_index: None,
            subsong_count: None,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    pub tag_config: TagConfig,
    pub field_mappings: Vec<FieldMappingRule>,
    pub list_chapters_as_files: bool,
}

pub fn read_track(path: &Path, id: u64) -> Result<Track, String> {
    read_track_with_options(path, id, &ReadOptions::default())
}

pub fn read_track_with_options(
    path: &Path,
    id: u64,
    opts: &ReadOptions,
) -> Result<Track, String> {
    let (tr, _) = read_track_and_covers_with_options(path, id, opts, false)?;
    Ok(tr)
}

pub fn read_track_and_covers_with_options(
    path: &Path,
    id: u64,
    opts: &ReadOptions,
    extract_covers: bool,
) -> Result<(Track, Option<Vec<CoverArt>>), String> {
    let fmeta = FileMeta::from_path(path);

    if is_asf_path(path) {
        let (tags, cover_count, mut covers, properties) =
            read_asf_tags_scan(path, &opts.field_mappings, extract_covers)?;
        let out_covs = if extract_covers && cover_count > 0 {
            covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
            Some(covers)
        } else {
            None
        };
        return Ok((
            fmeta.into_track(
                id,
                path,
                tags,
                cover_count,
                properties,
                ("WMA".to_string(), "ASF".to_string()),
            ),
            out_covs,
        ));
    }

    if is_matroska_path(path) {
        let (tags, cover_count, mut covers, properties, _chapters) =
            read_matroska_tags_scan(path, &opts.field_mappings, extract_covers, false)?;
        let out_covs = if extract_covers && cover_count > 0 {
            covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
            Some(covers)
        } else {
            None
        };
        return Ok((
            fmeta.into_track(
                id,
                path,
                tags,
                cover_count,
                properties,
                ("Matroska".to_string(), "Matroska".to_string()),
            ),
            out_covs,
        ));
    }

    if is_ape_ext_path(path) {
        let (tags, cover_count, mut covers, properties, tag_summary, tag_read) =
            read_ape_ext_tags_scan(path, &opts.tag_config, &opts.field_mappings, extract_covers)?;
        let out_covs = if extract_covers && cover_count > 0 {
            covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
            Some(covers)
        } else {
            None
        };
        return Ok((
            fmeta.into_track(
                id,
                path,
                tags,
                cover_count,
                properties,
                (tag_summary, tag_read),
            ),
            out_covs,
        ));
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

    let mut flac_covers: Option<Vec<CoverArt>> = None;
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
                tag_read = "ID3v2".to_string();
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.ape
                && let Some(ape) = mpeg.ape()
            {
                tag_read = "APEv2".to_string();
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = mpeg.id3v1()
            {
                tag_read = "ID3v1".to_string();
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
                tag_read = "Vorbis".to_string();
                read_vorbis_into(vc, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v2
                && let Some(id3v2) = flac.id3v2()
            {
                tag_read = "ID3v2".to_string();
                read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            }
            cover_count = flac.pictures().len();
            if extract_covers && cover_count > 0 {
                flac_covers = Some(pictures_to_cover_arts(flac.pictures().iter().map(|(p, _)| p)));
            }
            tagged_file_opt = Some(flac.into());
        }
        Some(FileType::Vorbis) => {
            let mut r = probe.into_inner();
            let vf = VorbisFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Vorbis ({}): {e}", path.display()))?;
            present_types.push("Vorbis");
            tag_read = "Vorbis".to_string();
            cover_count = read_vorbis_into(vf.vorbis_comments(), &opts.field_mappings, &mut tags);
            tagged_file_opt = Some(vf.into());
        }
        Some(FileType::Opus) => {
            let mut r = probe.into_inner();
            let of = OpusFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Opus ({}): {e}", path.display()))?;
            present_types.push("Vorbis");
            tag_read = "Vorbis".to_string();
            cover_count = read_vorbis_into(of.vorbis_comments(), &opts.field_mappings, &mut tags);
            tagged_file_opt = Some(of.into());
        }
        Some(FileType::Speex) => {
            let mut r = probe.into_inner();
            let sf = SpeexFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read Speex ({}): {e}", path.display()))?;
            present_types.push("Vorbis");
            tag_read = "Vorbis".to_string();
            cover_count = read_vorbis_into(sf.vorbis_comments(), &opts.field_mappings, &mut tags);
            tagged_file_opt = Some(sf.into());
        }
        Some(FileType::Mp4) => {
            let mut r = probe.into_inner();
            let mp4 = Mp4File::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP4 ({}): {e}", path.display()))?;
            if let Some(ilst) = mp4.ilst() {
                present_types.push("MP4");
                tag_read = "MP4".to_string();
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
                tag_read = "APEv2".to_string();
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v2
                && let Some(id3v2) = ape_f.id3v2()
            {
                tag_read = "ID3v2".to_string();
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = ape_f.id3v1()
            {
                tag_read = "ID3v1".to_string();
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
                tag_read = "APEv2".to_string();
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = wv.id3v1()
            {
                tag_read = "ID3v1".to_string();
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
                tag_read = "APEv2".to_string();
                cover_count = read_ape_into(ape, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = mpc.id3v1()
            {
                tag_read = "ID3v1".to_string();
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
                tag_read = "ID3v2".to_string();
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if let Some(riff) = wav.riff_info() {
                tag_read = "RIFF".to_string();
                let generic = Tag::from(riff.clone());
                read_generic_tag_into(
                    &generic,
                    Some(crate::core::settings::TagFamily::Riff),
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
                tag_read = "ID3v2".to_string();
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if let Some(chunks) = aiff.text_chunks() {
                tag_read = "AIFF".to_string();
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
                tag_read = "ID3v2".to_string();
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
                tag_read = "ID3v2".to_string();
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if let Some(chunks) = dff.text_chunks() {
                tag_read = "DFF".to_string();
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
                tag_read = "ID3v2".to_string();
                cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut tags);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = aac.id3v1()
            {
                tag_read = "ID3v1".to_string();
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
    let (is_vbr, channel_mode) =
        detect_vbr_and_channel_mode(path, tf.file_type(), props.channels());
    let properties = AudioProperties {
        duration_secs: props.duration().as_secs(),
        bitrate_kbps: props.audio_bitrate().or_else(|| props.overall_bitrate()),
        sample_rate_hz: props.sample_rate(),
        channels: props.channels(),
        bit_depth: props.bit_depth(),
        is_vbr,
        channel_mode,
        format_name: format_label(tf.file_type()),
    };

    let out_covs = if extract_covers && cover_count > 0 {
        flac_covers.or_else(|| {
            let tag_opt = match tag_read.as_str() {
                "ID3v2" => tf.tag(lofty::tag::TagType::Id3v2),
                "APEv2" => tf.tag(lofty::tag::TagType::Ape),
                "Vorbis" => tf.tag(lofty::tag::TagType::VorbisComments),
                "MP4" => tf.tag(lofty::tag::TagType::Mp4Ilst),
                _ => tf.primary_tag().or_else(|| tf.first_tag()),
            }
            .or_else(|| tf.primary_tag().or_else(|| tf.first_tag()));
            tag_opt.map(|t| pictures_to_cover_arts(t.pictures()))
        })
    } else {
        None
    };

    let tag_summary = if present_types.is_empty() {
        "-".to_string()
    } else {
        present_types.join(", ")
    };

    Ok((
        fmeta.into_track(
            id,
            path,
            tags,
            cover_count,
            properties,
            (tag_summary, tag_read),
        ),
        out_covs,
    ))
}
