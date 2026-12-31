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

use super::ape_ext::{is_ape_ext_path, read_ape_ext_tags_scan};
use super::asf::read_asf_tags_scan;
use super::audio_props::{
    detect_mpeg_vbr_and_mode_reader, detect_vbr_and_channel_mode, finish_mpeg_vbr_and_channel_mode,
};
use super::containers::{
    TagReadAccum, read_ape_id3v1_container, read_id3v2_fallback_container, read_vorbis_container,
};
use super::covers::pictures_to_cover_arts_raw;
use super::formats::{format_label, is_asf_path, is_matroska_path, is_mp4_path, tag_type_label};
use super::generic::read_generic_tag_into;
use super::matroska::read_matroska_tags_scan;
use super::mp4::{inspect_mp4_video_dimensions, read_ilst_into};
use super::vorbis::read_vorbis_into;
use crate::core::date::format_system_time;
use crate::core::model::{AudioProperties, CoverArt, CoverEdit, CoverKind, SharedTagData, TagData, Track};
use crate::core::settings::{FieldMappingRule, TagConfig};

struct FileMeta {
    file_name: String,
    file_size_bytes: u64,
    file_mod_date: String,
    file_create_date: String,
}

impl FileMeta {
    fn from_metadata(path: &Path, meta: Option<fs::Metadata>) -> Self {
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

    fn from_path(path: &Path) -> Self {
        let meta = match fs::metadata(path) {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::debug!(path = %path.display(), error = %e, "Failed to read file metadata");
                None
            }
        };
        Self::from_metadata(path, meta)
    }

    fn from_open_file(path: &Path, file: &fs::File) -> Self {
        let meta = match file.metadata() {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::debug!(path = %path.display(), error = %e, "Failed to read open file metadata");
                None
            }
        };
        Self::from_metadata(path, meta)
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
        let shared = SharedTagData::from(tags);
        Track {
            id,
            path: path.to_path_buf(),
            file_name: self.file_name,
            original_tags: shared.clone(),
            current_tags: shared,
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

fn finalize_extracted_covers(
    extract_covers: bool,
    cover_count: usize,
    mut covers: Vec<CoverArt>,
) -> Option<Vec<CoverArt>> {
    if extract_covers && cover_count > 0 {
        covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
        Some(covers)
    } else {
        None
    }
}

pub fn read_track_and_covers_with_options(
    path: &Path,
    id: u64,
    opts: &ReadOptions,
    extract_covers: bool,
) -> Result<(Track, Option<Vec<CoverArt>>), String> {
    if is_asf_path(path) {
        let fmeta = FileMeta::from_path(path);
        let (tags, cover_count, covers, properties) =
            read_asf_tags_scan(path, &opts.field_mappings, extract_covers)?;
        return Ok((
            fmeta.into_track(
                id,
                path,
                tags,
                cover_count,
                properties,
                ("WMA".to_string(), "ASF".to_string()),
            ),
            finalize_extracted_covers(extract_covers, cover_count, covers),
        ));
    }

    if is_matroska_path(path) {
        let fmeta = FileMeta::from_path(path);
        let (tags, cover_count, covers, properties, _chapters) =
            read_matroska_tags_scan(path, &opts.field_mappings, extract_covers, false)?;
        return Ok((
            fmeta.into_track(
                id,
                path,
                tags,
                cover_count,
                properties,
                ("Matroska".to_string(), "Matroska".to_string()),
            ),
            finalize_extracted_covers(extract_covers, cover_count, covers),
        ));
    }

    if is_ape_ext_path(path) {
        let fmeta = FileMeta::from_path(path);
        let (tags, cover_count, covers, properties, tag_summary, tag_read) =
            read_ape_ext_tags_scan(path, &opts.tag_config, &opts.field_mappings, extract_covers)?;
        return Ok((
            fmeta.into_track(
                id,
                path,
                tags,
                cover_count,
                properties,
                (tag_summary, tag_read),
            ),
            finalize_extracted_covers(extract_covers, cover_count, covers),
        ));
    }

    let file = fs::File::open(path)
        .map_err(|e| format!("Failed to open file ({}): {e}", path.display()))?;
    let fmeta = FileMeta::from_open_file(path, &file);
    let probe = Probe::new(std::io::BufReader::new(file))
        .guess_file_type()
        .map_err(|e| format!("Failed to probe file ({}): {e}", path.display()))?;

    let parse_opts = ParseOptions::new();
    let file_type = probe.file_type();
    let mut acc = TagReadAccum::new();
    let tagged_file_opt: Option<TaggedFile>;

    let mut flac_covers: Option<Vec<CoverArt>> = None;
    let mut mpeg_vbr_mode: Option<(Option<bool>, Option<String>)> = None;
    match file_type {
        Some(FileType::Mpeg) => {
            let mut r = probe.into_inner();
            let mpeg = MpegFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP3 ({}): {e}", path.display()))?;
            mpeg_vbr_mode = Some(detect_mpeg_vbr_and_mode_reader(&mut r, path));
            if mpeg.id3v2().is_some() {
                acc.record_present("ID3v2");
            }
            if mpeg.ape().is_some() {
                acc.record_present("APEv2");
            }
            if mpeg.id3v1().is_some() {
                acc.record_present("ID3v1");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = mpeg.id3v2()
            {
                acc.read_id3v2(id3v2, opts);
            } else if opts.tag_config.read.ape
                && let Some(ape) = mpeg.ape()
            {
                acc.read_ape(ape, opts);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = mpeg.id3v1()
            {
                acc.read_id3v1(id3v1, opts);
            }
            tagged_file_opt = Some(mpeg.into());
        }
        Some(FileType::Flac) => {
            let mut r = probe.into_inner();
            let flac = FlacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read FLAC ({}): {e}", path.display()))?;
            if flac.vorbis_comments().is_some() {
                acc.record_present("Vorbis");
            }
            if flac.id3v2().is_some() {
                acc.record_present("ID3v2");
            }
            if let Some(vc) = flac.vorbis_comments() {
                acc.tag_read = "Vorbis".to_string();
                read_vorbis_into(vc, &opts.field_mappings, &mut acc.tags);
            } else if opts.tag_config.read.id3v2
                && let Some(id3v2) = flac.id3v2()
            {
                acc.read_id3v2(id3v2, opts);
            }
            acc.cover_count = flac.pictures().len();
            if extract_covers && acc.cover_count > 0 {
                flac_covers = Some(pictures_to_cover_arts_raw(
                    flac.pictures().iter().map(|(p, _)| p),
                ));
            }
            tagged_file_opt = Some(flac.into());
        }
        Some(FileType::Vorbis) => {
            let vf = read_vorbis_container::<VorbisFile>(probe, parse_opts, "Vorbis", path, opts, &mut acc)?;
            tagged_file_opt = Some(vf.into());
        }
        Some(FileType::Opus) => {
            let of = read_vorbis_container::<OpusFile>(probe, parse_opts, "Opus", path, opts, &mut acc)?;
            tagged_file_opt = Some(of.into());
        }
        Some(FileType::Speex) => {
            let sf = read_vorbis_container::<SpeexFile>(probe, parse_opts, "Speex", path, opts, &mut acc)?;
            tagged_file_opt = Some(sf.into());
        }
        Some(FileType::Mp4) => {
            let mut r = probe.into_inner();
            let mp4 = Mp4File::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read MP4 ({}): {e}", path.display()))?;
            if let Some(ilst) = mp4.ilst() {
                acc.record_present("MP4");
                acc.tag_read = "MP4".to_string();
                acc.cover_count = read_ilst_into(ilst, &opts.field_mappings, &mut acc.tags);
            }
            tagged_file_opt = Some(mp4.into());
        }
        Some(FileType::Ape) => {
            let ape_f = read_ape_id3v1_container::<ApeFile>(probe, parse_opts, "APE", path, opts, &mut acc)?;
            tagged_file_opt = Some(ape_f.into());
        }
        Some(FileType::WavPack) => {
            let wv = read_ape_id3v1_container::<WavPackFile>(probe, parse_opts, "WavPack", path, opts, &mut acc)?;
            tagged_file_opt = Some(wv.into());
        }
        Some(FileType::Mpc) => {
            let mpc = read_ape_id3v1_container::<MpcFile>(probe, parse_opts, "MPC", path, opts, &mut acc)?;
            tagged_file_opt = Some(mpc.into());
        }
        Some(FileType::Wav) => {
            let wav =
                read_id3v2_fallback_container::<WavFile>(probe, parse_opts, "WAV", path, opts, &mut acc)?;
            tagged_file_opt = Some(wav.into());
        }
        Some(FileType::Aiff) => {
            let aiff = read_id3v2_fallback_container::<AiffFile>(
                probe,
                parse_opts,
                "AIFF",
                path,
                opts,
                &mut acc,
            )?;
            tagged_file_opt = Some(aiff.into());
        }
        Some(FileType::Dsf) => {
            let mut r = probe.into_inner();
            let dsf = DsfFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DSF ({}): {e}", path.display()))?;
            if dsf.id3v2().is_some() {
                acc.record_present("ID3v2");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = dsf.id3v2()
            {
                acc.read_id3v2(id3v2, opts);
            }
            tagged_file_opt = Some(dsf.into());
        }
        Some(FileType::Dff) => {
            let mut r = probe.into_inner();
            let dff = DffFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read DFF ({}): {e}", path.display()))?;
            if dff.id3v2().is_some() {
                acc.record_present("ID3v2");
            }
            if dff.text_chunks().is_some() {
                acc.record_present("DFF");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = dff.id3v2()
            {
                acc.read_id3v2(id3v2, opts);
            } else if let Some(chunks) = dff.text_chunks() {
                acc.read_generic_fallback("DFF", Tag::from(chunks.clone()), None, opts);
            }
            tagged_file_opt = Some(dff.into());
        }
        Some(FileType::Aac) => {
            let mut r = probe.into_inner();
            let aac = AacFile::read_from(&mut r, parse_opts)
                .map_err(|e| format!("Failed to read AAC ({}): {e}", path.display()))?;
            if aac.id3v2().is_some() {
                acc.record_present("ID3v2");
            }
            if aac.id3v1().is_some() {
                acc.record_present("ID3v1");
            }
            if opts.tag_config.read.id3v2
                && let Some(id3v2) = aac.id3v2()
            {
                acc.read_id3v2(id3v2, opts);
            } else if opts.tag_config.read.id3v1
                && let Some(id3v1) = aac.id3v1()
            {
                acc.read_id3v1(id3v1, opts);
            }
            tagged_file_opt = Some(aac.into());
        }
        _ => {
            let tf = probe
                .read()
                .map_err(|e| format!("Failed to read tags ({}): {e}", path.display()))?;
            for t in tf.tags() {
                acc.record_present(tag_type_label(t.tag_type()));
            }
            if let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) {
                acc.tag_read = tag_type_label(tag.tag_type()).to_string();
                read_generic_tag_into(tag, None, &opts.field_mappings, &mut acc.tags);
                acc.cover_count = tag.pictures().len();
            }
            tagged_file_opt = Some(tf);
        }
    }

    let tf = tagged_file_opt.ok_or_else(|| "Unreadable audio file.".to_string())?;
    let props = tf.properties();
    let (is_vbr, channel_mode) = match mpeg_vbr_mode {
        Some(v) => finish_mpeg_vbr_and_channel_mode(v, props.channels()),
        None => detect_vbr_and_channel_mode(path, tf.file_type(), props.channels()),
    };
    let (video_width, video_height, video_bitrate_kbps) = if is_mp4_path(path) {
        if let Some((w, h)) = inspect_mp4_video_dimensions(path) {
            let vbr = match (props.overall_bitrate(), props.audio_bitrate()) {
                (Some(ov), Some(au)) if ov > au => Some(ov - au),
                (Some(ov), None) => Some(ov),
                _ => None,
            };
            (Some(w), Some(h), vbr)
        } else {
            (None, None, None)
        }
    } else {
        (None, None, None)
    };
    let properties = AudioProperties {
        duration_secs: props.duration().as_secs(),
        bitrate_kbps: props.audio_bitrate().or_else(|| props.overall_bitrate()),
        sample_rate_hz: props.sample_rate(),
        channels: props.channels(),
        bit_depth: props.bit_depth(),
        is_vbr,
        channel_mode,
        format_name: format_label(tf.file_type()),
        video_width,
        video_height,
        video_bitrate_kbps,
    };

    let out_covs = if extract_covers && acc.cover_count > 0 {
        flac_covers.or_else(|| {
            let tag_opt = match acc.tag_read.as_str() {
                "ID3v2" => tf.tag(lofty::tag::TagType::Id3v2),
                "APEv2" => tf.tag(lofty::tag::TagType::Ape),
                "Vorbis" => tf.tag(lofty::tag::TagType::VorbisComments),
                "MP4" => tf.tag(lofty::tag::TagType::Mp4Ilst),
                _ => tf.primary_tag().or_else(|| tf.first_tag()),
            }
            .or_else(|| tf.primary_tag().or_else(|| tf.first_tag()));
            tag_opt.map(|t| pictures_to_cover_arts_raw(t.pictures()))
        })
    } else {
        None
    };

    let tag_summary = if acc.present_types.is_empty() {
        "-".to_string()
    } else {
        acc.present_types.join(", ")
    };

    Ok((
        fmeta.into_track(
            id,
            path,
            acc.tags,
            acc.cover_count,
            properties,
            (tag_summary, acc.tag_read),
        ),
        out_covs,
    ))
}
