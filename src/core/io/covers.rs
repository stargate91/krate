use std::path::Path;

use lofty::file::TaggedFileExt;
use lofty::picture::PictureType;
use lofty::probe::Probe;

use super::ape_ext::{is_ape_ext_path, read_ape_ext_tags};
use super::asf::read_asf_tags;
use super::formats::{is_asf_path, is_matroska_path};
use super::matroska::read_matroska_tags;
use crate::core::model::{CoverArt, CoverKind};
use crate::core::settings::TagConfig;

pub(super) fn pictures_to_cover_arts<'a>(
    pics: impl IntoIterator<Item = &'a lofty::picture::Picture>,
) -> Vec<CoverArt> {
    pictures_to_cover_arts_inner(pics, true)
}

/// Extracts cover blobs without probing image dimensions (used when caching raw covers during scan).
pub(super) fn pictures_to_cover_arts_raw<'a>(
    pics: impl IntoIterator<Item = &'a lofty::picture::Picture>,
) -> Vec<CoverArt> {
    pictures_to_cover_arts_inner(pics, false)
}

fn pictures_to_cover_arts_inner<'a>(
    pics: impl IntoIterator<Item = &'a lofty::picture::Picture>,
    probe_dims: bool,
) -> Vec<CoverArt> {
    let mut covers: Vec<CoverArt> = pics
        .into_iter()
        .map(|p| {
            let mime = p
                .mime_type()
                .map(|m| m.as_str().to_string())
                .unwrap_or_else(|| match image::guess_format(p.data()) {
                    Ok(image::ImageFormat::Png) => "image/png".to_string(),
                    Ok(image::ImageFormat::WebP) => "image/webp".to_string(),
                    Ok(image::ImageFormat::Gif) => "image/gif".to_string(),
                    Ok(image::ImageFormat::Bmp) => "image/bmp".to_string(),
                    Ok(image::ImageFormat::Jpeg) => "image/jpeg".to_string(),
                    Ok(other) => {
                        tracing::debug!(format = ?other, "Uncommon embedded cover image format; labeling image/jpeg");
                        "image/jpeg".to_string()
                    }
                    Err(e) => {
                        tracing::debug!(error = %e, bytes = p.data().len(), "Cover picture missing MIME type and failed format sniff");
                        "image/jpeg".to_string()
                    }
                });
            let desc = p.description().unwrap_or("").to_string();
            let kind = cover_kind_from_lofty(p.pic_type());
            if probe_dims {
                CoverArt::from_bytes_full(kind, mime, desc, p.data().to_vec())
            } else {
                CoverArt {
                    pic_type: kind,
                    mime_type: mime,
                    description: desc,
                    data: std::sync::Arc::new(p.data().to_vec()),
                    width: None,
                    height: None,
                }
            }
        })
        .collect();
    // Put front cover first for intuitive display.
    covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
    covers
}

pub fn read_covers_from_disk(path: &Path) -> Result<Vec<CoverArt>, String> {
    if is_asf_path(path) {
        let (_, mut covers, _) = read_asf_tags(path)?;
        covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
        return Ok(covers);
    }
    if is_matroska_path(path) {
        let (_, mut covers, _, _) = read_matroska_tags(path)?;
        covers.sort_by_key(|c| if c.pic_type == CoverKind::Front { 0 } else { 1 });
        return Ok(covers);
    }
    if is_ape_ext_path(path) {
        let (_, mut covers, _, _, _) = read_ape_ext_tags(path, &TagConfig::default(), &[])?;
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

    Ok(pictures_to_cover_arts(tag.pictures()))
}

pub fn read_cover_from_disk(path: &Path) -> Result<Option<CoverArt>, String> {
    Ok(read_covers_from_disk(path)?.into_iter().next())
}

pub(super) fn cover_kind_to_lofty(kind: CoverKind) -> PictureType {
    match kind {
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

pub(super) fn cover_kind_from_lofty(pt: PictureType) -> CoverKind {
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

