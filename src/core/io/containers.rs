use std::path::Path;

use lofty::ape::{ApeFile, ApeTag};
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::AudioFile;
use lofty::id3::v1::Id3v1Tag;
use lofty::id3::v2::Id3v2Tag;
use lofty::iff::aiff::{AiffFile, AiffTextChunks};
use lofty::iff::wav::{RiffInfoList, WavFile};
use lofty::musepack::MpcFile;
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OpusFile, SpeexFile, VorbisFile};
use lofty::probe::Probe;
use lofty::tag::{Tag, TagType};
use lofty::wavpack::WavPackFile;

use super::ape::{build_updated_ape, read_ape_into};
use super::generic::{populate_generic_tag, read_generic_tag_into};
use super::id3v1::populate_id3v1;
use super::id3v2::{build_updated_id3v2, read_id3v2_into};
use super::read::ReadOptions;
use super::vorbis::{build_updated_vorbis, read_vorbis_into};
use super::write::SaveOptions;
use crate::core::model::{TagData, Track};
use crate::core::settings::TagFamily;

/// Shared accumulator for choosing primary tag family while recording all present tag types.
pub(super) struct TagReadAccum {
    pub tags: TagData,
    pub cover_count: usize,
    pub present_types: Vec<&'static str>,
    pub tag_read: String,
}

impl TagReadAccum {
    pub fn new() -> Self {
        Self {
            tags: TagData::default(),
            cover_count: 0,
            present_types: Vec::new(),
            tag_read: String::new(),
        }
    }

    pub fn record_present(&mut self, label: &'static str) {
        self.present_types.push(label);
    }

    pub fn read_id3v2(&mut self, id3v2: &Id3v2Tag, opts: &ReadOptions) {
        self.tag_read = "ID3v2".to_string();
        self.cover_count = read_id3v2_into(id3v2, &opts.field_mappings, &mut self.tags);
    }

    pub fn read_ape(&mut self, ape: &ApeTag, opts: &ReadOptions) {
        self.tag_read = "APEv2".to_string();
        self.cover_count = read_ape_into(ape, &opts.field_mappings, &mut self.tags);
    }

    pub fn read_id3v1(&mut self, id3v1: &Id3v1Tag, opts: &ReadOptions) {
        self.tag_read = "ID3v1".to_string();
        let generic = Tag::from(id3v1.clone());
        read_generic_tag_into(&generic, None, &opts.field_mappings, &mut self.tags);
    }

    pub fn read_generic_fallback(
        &mut self,
        label: &'static str,
        tag: Tag,
        family: Option<TagFamily>,
        opts: &ReadOptions,
    ) {
        self.tag_read = label.to_string();
        read_generic_tag_into(&tag, family, &opts.field_mappings, &mut self.tags);
    }
}

pub(super) trait VorbisContainer: AudioFile {
    fn vorbis_comments_ref(&self) -> &VorbisComments;
    fn vorbis_comments_mut_ref(&mut self) -> &mut VorbisComments;
}

impl VorbisContainer for VorbisFile {
    fn vorbis_comments_ref(&self) -> &VorbisComments {
        self.vorbis_comments()
    }
    fn vorbis_comments_mut_ref(&mut self) -> &mut VorbisComments {
        self.vorbis_comments_mut()
    }
}

impl VorbisContainer for OpusFile {
    fn vorbis_comments_ref(&self) -> &VorbisComments {
        self.vorbis_comments()
    }
    fn vorbis_comments_mut_ref(&mut self) -> &mut VorbisComments {
        self.vorbis_comments_mut()
    }
}

impl VorbisContainer for SpeexFile {
    fn vorbis_comments_ref(&self) -> &VorbisComments {
        self.vorbis_comments()
    }
    fn vorbis_comments_mut_ref(&mut self) -> &mut VorbisComments {
        self.vorbis_comments_mut()
    }
}

pub(super) fn read_vorbis_container<F: VorbisContainer>(
    probe: Probe<std::io::BufReader<std::fs::File>>,
    parse_opts: ParseOptions,
    format_name: &str,
    path: &Path,
    opts: &ReadOptions,
    acc: &mut TagReadAccum,
) -> Result<F, String> {
    let mut r = probe.into_inner();
    let container = F::read_from(&mut r, parse_opts)
        .map_err(|e| format!("Failed to read {format_name} ({}): {e}", path.display()))?;
    acc.record_present("Vorbis");
    acc.tag_read = "Vorbis".to_string();
    acc.cover_count = read_vorbis_into(
        container.vorbis_comments_ref(),
        &opts.field_mappings,
        &mut acc.tags,
    );
    Ok(container)
}

pub(super) fn write_vorbis_container<F: VorbisContainer>(
    probe: Probe<std::io::BufReader<std::fs::File>>,
    parse_opts: ParseOptions,
    format_name: &str,
    track: &Track,
    opts: &SaveOptions,
    write_opts: WriteOptions,
) -> Result<(), String> {
    let mut r = probe.into_inner();
    let mut container = F::read_from(&mut r, parse_opts)
        .map_err(|e| format!("Failed to read {format_name} before save: {e}"))?;
    drop(r);

    let existing = container.vorbis_comments_ref().clone();
    let updated = build_updated_vorbis(Some(existing), track, opts, true)?;
    *container.vorbis_comments_mut_ref() = updated;

    container
        .save_to_path(&track.path, write_opts)
        .map_err(|e| format!("Failed to save {format_name} ({}): {e}", track.path.display()))
}

pub(super) trait ApeId3v1Container: AudioFile {
    fn ape_ref(&self) -> Option<&ApeTag>;
    fn set_ape_tag(&mut self, tag: ApeTag);
    fn remove_ape_tag(&mut self);
    fn id3v2_ref(&self) -> Option<&Id3v2Tag> {
        None
    }
    fn id3v1_ref(&self) -> Option<&Id3v1Tag>;
    fn set_id3v1_tag(&mut self, tag: Id3v1Tag);
    fn remove_id3v1_tag(&mut self);
}

impl ApeId3v1Container for ApeFile {
    fn ape_ref(&self) -> Option<&ApeTag> {
        self.ape()
    }
    fn set_ape_tag(&mut self, tag: ApeTag) {
        self.set_ape(tag);
    }
    fn remove_ape_tag(&mut self) {
        self.remove_ape();
    }
    fn id3v2_ref(&self) -> Option<&Id3v2Tag> {
        self.id3v2()
    }
    fn id3v1_ref(&self) -> Option<&Id3v1Tag> {
        self.id3v1()
    }
    fn set_id3v1_tag(&mut self, tag: Id3v1Tag) {
        self.set_id3v1(tag);
    }
    fn remove_id3v1_tag(&mut self) {
        self.remove_id3v1();
    }
}

impl ApeId3v1Container for WavPackFile {
    fn ape_ref(&self) -> Option<&ApeTag> {
        self.ape()
    }
    fn set_ape_tag(&mut self, tag: ApeTag) {
        self.set_ape(tag);
    }
    fn remove_ape_tag(&mut self) {
        self.remove_ape();
    }
    fn id3v1_ref(&self) -> Option<&Id3v1Tag> {
        self.id3v1()
    }
    fn set_id3v1_tag(&mut self, tag: Id3v1Tag) {
        self.set_id3v1(tag);
    }
    fn remove_id3v1_tag(&mut self) {
        self.remove_id3v1();
    }
}

impl ApeId3v1Container for MpcFile {
    fn ape_ref(&self) -> Option<&ApeTag> {
        self.ape()
    }
    fn set_ape_tag(&mut self, tag: ApeTag) {
        self.set_ape(tag);
    }
    fn remove_ape_tag(&mut self) {
        self.remove_ape();
    }
    fn id3v1_ref(&self) -> Option<&Id3v1Tag> {
        self.id3v1()
    }
    fn set_id3v1_tag(&mut self, tag: Id3v1Tag) {
        self.set_id3v1(tag);
    }
    fn remove_id3v1_tag(&mut self) {
        self.remove_id3v1();
    }
}

pub(super) fn read_ape_id3v1_container<F: ApeId3v1Container>(
    probe: Probe<std::io::BufReader<std::fs::File>>,
    parse_opts: ParseOptions,
    format_name: &str,
    path: &Path,
    opts: &ReadOptions,
    acc: &mut TagReadAccum,
) -> Result<F, String> {
    let mut r = probe.into_inner();
    let container = F::read_from(&mut r, parse_opts)
        .map_err(|e| format!("Failed to read {format_name} ({}): {e}", path.display()))?;
    if container.ape_ref().is_some() {
        acc.record_present("APEv2");
    }
    if container.id3v2_ref().is_some() {
        acc.record_present("ID3v2");
    }
    if container.id3v1_ref().is_some() {
        acc.record_present("ID3v1");
    }
    if opts.tag_config.read.ape
        && let Some(ape) = container.ape_ref()
    {
        acc.read_ape(ape, opts);
    } else if opts.tag_config.read.id3v2
        && let Some(id3v2) = container.id3v2_ref()
    {
        acc.read_id3v2(id3v2, opts);
    } else if opts.tag_config.read.id3v1
        && let Some(id3v1) = container.id3v1_ref()
    {
        acc.read_id3v1(id3v1, opts);
    }
    Ok(container)
}

pub(super) fn write_ape_id3v1_container<F: ApeId3v1Container>(
    probe: Probe<std::io::BufReader<std::fs::File>>,
    parse_opts: ParseOptions,
    format_name: &str,
    track: &Track,
    opts: &SaveOptions,
    write_opts: WriteOptions,
) -> Result<(), String> {
    let mut r = probe.into_inner();
    let mut container = F::read_from(&mut r, parse_opts)
        .map_err(|e| format!("Failed to read {format_name} before save: {e}"))?;
    drop(r);

    if opts.tag_config.remove.ape {
        container.remove_ape_tag();
    } else if opts.tag_config.write.ape || !opts.tag_config.write.id3v1 {
        let existing = container.ape_ref().cloned();
        let updated = build_updated_ape(existing, track, opts)?;
        container.set_ape_tag(updated);
    }
    if opts.tag_config.remove.id3v1 || opts.remove_others {
        container.remove_id3v1_tag();
    } else if opts.tag_config.write.id3v1 {
        let mut v1 = container.id3v1_ref().cloned().unwrap_or_default();
        populate_id3v1(&mut v1, track);
        container.set_id3v1_tag(v1);
    }

    container
        .save_to_path(&track.path, write_opts)
        .map_err(|e| format!("Failed to save {format_name} ({}): {e}", track.path.display()))
}

pub(super) trait Id3v2Slot {
    fn id3v2_cloned(&self) -> Option<Id3v2Tag>;
    fn set_id3v2_slot(&mut self, tag: Id3v2Tag);
    fn remove_id3v2_slot(&mut self);
}

pub(super) trait Id3v1Slot {
    fn id3v1_cloned(&self) -> Option<Id3v1Tag>;
    fn set_id3v1_slot(&mut self, tag: Id3v1Tag);
    fn remove_id3v1_slot(&mut self);
}

macro_rules! impl_id3v2_slot {
    ($($ty:ty),* $(,)?) => {
        $(
            impl Id3v2Slot for $ty {
                fn id3v2_cloned(&self) -> Option<Id3v2Tag> {
                    self.id3v2().cloned()
                }
                fn set_id3v2_slot(&mut self, tag: Id3v2Tag) {
                    let _ = self.set_id3v2(tag);
                }
                fn remove_id3v2_slot(&mut self) {
                    let _ = self.remove_id3v2();
                }
            }
        )*
    };
}

macro_rules! impl_id3v1_slot {
    ($($ty:ty),* $(,)?) => {
        $(
            impl Id3v1Slot for $ty {
                fn id3v1_cloned(&self) -> Option<Id3v1Tag> {
                    self.id3v1().cloned()
                }
                fn set_id3v1_slot(&mut self, tag: Id3v1Tag) {
                    let _ = self.set_id3v1(tag);
                }
                fn remove_id3v1_slot(&mut self) {
                    let _ = self.remove_id3v1();
                }
            }
        )*
    };
}

impl_id3v2_slot!(
    lofty::mpeg::MpegFile,
    lofty::iff::wav::WavFile,
    lofty::iff::aiff::AiffFile,
    lofty::dsf::DsfFile,
    lofty::iff::dff::DffFile,
    lofty::aac::AacFile,
);

impl_id3v1_slot!(lofty::mpeg::MpegFile, lofty::aac::AacFile);

pub(super) fn apply_id3v2_slot<C: Id3v2Slot>(
    container: &mut C,
    track: &Track,
    opts: &SaveOptions,
) -> Result<(), String> {
    if opts.tag_config.remove.id3v2 {
        container.remove_id3v2_slot();
    } else if opts.tag_config.write.id3v2 {
        let updated = build_updated_id3v2(container.id3v2_cloned(), track, opts)?;
        container.set_id3v2_slot(updated);
    }
    Ok(())
}

pub(super) fn apply_id3v1_slot<C: Id3v1Slot>(
    container: &mut C,
    track: &Track,
    force_remove: bool,
    write_enabled: bool,
) {
    if force_remove {
        container.remove_id3v1_slot();
    } else if write_enabled {
        let mut v1 = container.id3v1_cloned().unwrap_or_default();
        populate_id3v1(&mut v1, track);
        container.set_id3v1_slot(v1);
    }
}

pub(super) trait Id3v2FallbackContainer: AudioFile + Id3v2Slot {
    const SECONDARY_LABEL: &'static str;
    const SECONDARY_TAG_TYPE: TagType;
    const TAG_FAMILY: Option<TagFamily>;

    fn secondary_as_tag(&self) -> Option<Tag>;
    fn set_secondary_from_tag(&mut self, tag: Tag);
    fn remove_secondary_tag(&mut self);
}

impl Id3v2FallbackContainer for WavFile {
    const SECONDARY_LABEL: &'static str = "RIFF";
    const SECONDARY_TAG_TYPE: TagType = TagType::RiffInfo;
    const TAG_FAMILY: Option<TagFamily> = Some(TagFamily::Riff);

    fn secondary_as_tag(&self) -> Option<Tag> {
        self.riff_info().cloned().map(Tag::from)
    }
    fn set_secondary_from_tag(&mut self, tag: Tag) {
        self.set_riff_info(RiffInfoList::from(tag));
    }
    fn remove_secondary_tag(&mut self) {
        self.remove_riff_info();
    }
}

impl Id3v2FallbackContainer for AiffFile {
    const SECONDARY_LABEL: &'static str = "AIFF";
    const SECONDARY_TAG_TYPE: TagType = TagType::AiffText;
    const TAG_FAMILY: Option<TagFamily> = None;

    fn secondary_as_tag(&self) -> Option<Tag> {
        self.text_chunks().cloned().map(Tag::from)
    }
    fn set_secondary_from_tag(&mut self, tag: Tag) {
        self.set_text_chunks(AiffTextChunks::from(tag));
    }
    fn remove_secondary_tag(&mut self) {
        self.remove_text_chunks();
    }
}

pub(super) fn read_id3v2_fallback_container<F: Id3v2FallbackContainer>(
    probe: Probe<std::io::BufReader<std::fs::File>>,
    parse_opts: ParseOptions,
    format_name: &str,
    path: &Path,
    opts: &ReadOptions,
    acc: &mut TagReadAccum,
) -> Result<F, String> {
    let mut r = probe.into_inner();
    let container = F::read_from(&mut r, parse_opts)
        .map_err(|e| format!("Failed to read {format_name} ({}): {e}", path.display()))?;
    let id3v2 = container.id3v2_cloned();
    let secondary = container.secondary_as_tag();
    if id3v2.is_some() {
        acc.record_present("ID3v2");
    }
    if secondary.is_some() {
        acc.record_present(F::SECONDARY_LABEL);
    }
    if opts.tag_config.read.id3v2
        && let Some(ref v2) = id3v2
    {
        acc.read_id3v2(v2, opts);
    } else if let Some(sec) = secondary {
        acc.read_generic_fallback(F::SECONDARY_LABEL, sec, F::TAG_FAMILY, opts);
    }
    Ok(container)
}

pub(super) fn write_id3v2_fallback_container<F: Id3v2FallbackContainer>(
    probe: Probe<std::io::BufReader<std::fs::File>>,
    parse_opts: ParseOptions,
    format_name: &str,
    track: &Track,
    opts: &SaveOptions,
    write_opts: WriteOptions,
) -> Result<(), String> {
    let mut r = probe.into_inner();
    let mut container = F::read_from(&mut r, parse_opts)
        .map_err(|e| format!("Failed to read {format_name} before save: {e}"))?;
    drop(r);

    apply_id3v2_slot(&mut container, track, opts)?;
    if opts.remove_others && opts.tag_config.write.id3v2 {
        container.remove_secondary_tag();
    } else {
        let mut tag = container
            .secondary_as_tag()
            .unwrap_or_else(|| Tag::new(F::SECONDARY_TAG_TYPE));
        let unmapped =
            populate_generic_tag(&mut tag, track, F::TAG_FAMILY, &opts.field_mappings, false)?;
        for (k, vals) in unmapped {
            if vals.iter().any(|v| !v.trim().is_empty()) {
                tracing::warn!(
                    path = %track.path.display(),
                    format = %format_name,
                    field = %k,
                    "Skipping unsupported custom field in fallback tag"
                );
            }
        }
        container.set_secondary_from_tag(tag);
    }
    container
        .save_to_path(&track.path, write_opts)
        .map_err(|e| format!("Failed to save {format_name} ({}): {e}", track.path.display()))
}
