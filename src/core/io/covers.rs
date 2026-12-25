use std::path::Path;

use lofty::file::TaggedFileExt;
use lofty::probe::Probe;

use super::mapping::{is_asf_path, is_matroska_path};
use crate::core::model::{CoverArt, CoverKind};
use crate::core::settings::TagConfig;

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

