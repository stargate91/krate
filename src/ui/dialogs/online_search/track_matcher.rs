use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::{CoverArt, Track};
use crate::core::online_match::{auto_align_by_duration, auto_align_by_title};
use crate::core::workspace::WorkspaceState;
use crate::ui::cover_preview::load_cover_texture_from_bytes;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::scrollbar::krate_scroll_vertical;

use super::OnlineSearchDialogState;

pub(super) fn ensure_mb_cover_texture(
    online: &mut OnlineSearchDialogState,
    ctx: &egui::Context,
    art: &CoverArt,
    mbid: &str,
) -> Option<egui::TextureId> {
    if let Some((cached_id, tex)) = &online.cover_texture
        && cached_id == mbid
    {
        return Some(tex.id());
    }
    let tex = load_cover_texture_from_bytes(ctx, format!("mb_cover_{mbid}"), &art.data, Some(160))?;
    let id = tex.id();
    online.cover_texture = Some((mbid.to_string(), tex));
    Some(id)
}

pub(super) fn ensure_mb_cover_zoom_texture(
    online: &mut OnlineSearchDialogState,
    ctx: &egui::Context,
    art: &CoverArt,
    mbid: &str,
) -> Option<egui::TextureId> {
    if let Some((cached_id, tex)) = &online.cover_zoom_texture
        && cached_id == mbid
    {
        return Some(tex.id());
    }
    let tex = load_cover_texture_from_bytes(ctx, format!("mb_cover_zoom_{mbid}"), &art.data, None)?;
    let id = tex.id();
    online.cover_zoom_texture = Some((mbid.to_string(), tex));
    Some(id)
}

pub(super) fn render_release_detail_and_matcher(
    online: &mut OnlineSearchDialogState,
    ws: &WorkspaceState,
    s: &Strings,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
) {
    let Some(detail) = online.selected_detail.clone() else {
        ui.label(s.lbl_mb_select_release);
        return;
    };

    let covers_clone = online.covers.clone();
    if online.cover_preview_idx >= covers_clone.len() {
        online.cover_preview_idx = 0;
    }
    let cov_idx = online.cover_preview_idx;
    let active_cover = covers_clone.get(cov_idx).cloned();

    ui.horizontal(|ui| {
        let tex_id_key = format!("{}_{cov_idx}", detail.id);
        if let Some(art) = &active_cover
            && let Some(tex_id) = ensure_mb_cover_texture(online, ctx, art, &tex_id_key)
        {
            let img_resp = ui
                .add(
                    egui::Image::new((tex_id, egui::vec2(72.0, 72.0))).sense(egui::Sense::click()),
                )
                .on_hover_text("Click to zoom cover preview");
            if img_resp.clicked() {
                online.cover_zoom_open = true;
            }
        }
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(format!("{} - {} ({})", detail.artist, detail.title, detail.year))
                    .strong(),
            );
            if !detail.label.is_empty()
                || !detail.genre.is_empty()
                || !detail.release_type.is_empty()
            {
                ui.label(
                    egui::RichText::new(format!(
                        "{} {} {}",
                        detail.label, detail.genre, detail.release_type
                    ))
                    .small()
                    .color(ui.visuals().weak_text_color()),
                );
            }
            if let Some(art) = &active_cover {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Cover {}/{}: {} ({}x{} px, {} KB)",
                            cov_idx + 1,
                            covers_clone.len(),
                            art.pic_type.label(),
                            art.width.unwrap_or(0),
                            art.height.unwrap_or(0),
                            art.size_kb()
                        ))
                        .small(),
                    );
                    if covers_clone.len() > 1 {
                        if ui.small_button("<").clicked() {
                            online.cover_preview_idx = if cov_idx == 0 {
                                covers_clone.len() - 1
                            } else {
                                cov_idx - 1
                            };
                        }
                        if ui.small_button(">").clicked() {
                            online.cover_preview_idx = (cov_idx + 1) % covers_clone.len();
                        }
                    }
                });
                ui.checkbox(&mut online.apply_cover, s.lbl_mb_embed_cover);
            } else if online.fetch_cover {
                ui.label(
                    egui::RichText::new(s.lbl_mb_no_cover)
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            }
        });
    });

    if online.cover_only_mode {
        ui.label(
            egui::RichText::new(
                "Cover-only mode active: existing tag fields will not be modified.",
            )
            .small()
            .color(rack_ui::theme_tokens(ui.ctx()).accent_text),
        );
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(s.lbl_import_fields).small());
            ui.checkbox(&mut online.import_fields.title, s.field_title);
            ui.checkbox(&mut online.import_fields.artist, s.field_artist);
            ui.checkbox(&mut online.import_fields.album, s.field_album);
            ui.checkbox(&mut online.import_fields.album_artist, s.field_album_artist);
            ui.checkbox(&mut online.import_fields.year, s.field_year);
            ui.checkbox(&mut online.import_fields.track, s.field_track);
            ui.checkbox(&mut online.import_fields.disc, s.field_disc);
            ui.checkbox(&mut online.import_fields.genre, s.field_genre);
            ui.checkbox(&mut online.import_fields.label_catno, "Label/Cat#");
            ui.checkbox(&mut online.import_fields.ids_and_isrc, "MBIDs/ISRC");
            ui.checkbox(&mut online.import_fields.release_meta, "Barcode/Country/Type");
        });
    }

    let max_offset = detail.tracks.len().saturating_sub(1);
    online.track_offset = online.track_offset.min(max_offset);
    ui.horizontal_wrapped(|ui| {
        ui.label(s.lbl_mb_offset);
        ui.add(egui::DragValue::new(&mut online.track_offset).range(0..=max_offset));
        if ui
            .button(s.btn_mb_auto_align)
            .on_hover_text(s.tip_mb_auto_align)
            .clicked()
        {
            let local_refs: Vec<&Track> = online
                .local_track_ids
                .iter()
                .flatten()
                .filter_map(|id| ws.track_by_id(*id))
                .collect();
            let slice = detail
                .tracks
                .get(online.track_offset..)
                .unwrap_or(&detail.tracks);
            online.local_track_ids = auto_align_by_duration(&local_refs, slice)
                .into_iter()
                .map(Some)
                .collect();
        }
        if ui
            .button("Auto-align by Title")
            .on_hover_text("Sort local tracks to match release titles via edit distance")
            .clicked()
        {
            let local_refs: Vec<&Track> = online
                .local_track_ids
                .iter()
                .flatten()
                .filter_map(|id| ws.track_by_id(*id))
                .collect();
            let slice = detail
                .tracks
                .get(online.track_offset..)
                .unwrap_or(&detail.tracks);
            online.local_track_ids = auto_align_by_title(&local_refs, slice)
                .into_iter()
                .map(Some)
                .collect();
        }
    });

    ui.separator();
    let local_len = online.local_track_ids.len();
    let mut swap_pair: Option<(usize, usize)> = None;
    let mut server_swap: Option<(usize, usize)> = None;
    let mut insert_gap_at: Option<usize> = None;
    let mut remove_gap_at: Option<usize> = None;

    krate_scroll_vertical(ui, "mb_tracks_scroll", Some(190.0), |ui| {
            for pos in 0..local_len {
                let local_opt = online.local_track_ids[pos];
                let local_track = local_opt.and_then(|local_id| ws.track_by_id(local_id));
                let local_name = local_track
                    .map(|t| t.file_name.as_str())
                    .unwrap_or("— (skip / gap) —");
                let mb_idx = pos + online.track_offset;
                let mb_tr_opt = detail.tracks.get(mb_idx);
                let mb_label = mb_tr_opt
                    .map(|tr| format!("{}.{:02} {}", tr.disc, tr.position, tr.title))
                    .unwrap_or_else(|| s.lbl_mb_unmatched_track.to_string());

                ui.horizontal(|ui| {
                    if small_icon_button(ui, IconKind::ArrowUp, pos > 0).clicked() {
                        swap_pair = Some((pos, pos - 1));
                    }
                    if small_icon_button(ui, IconKind::ArrowDown, pos + 1 < local_len).clicked() {
                        swap_pair = Some((pos, pos + 1));
                    }
                    if local_opt.is_none() {
                        if ui.small_button("-Gap").clicked() {
                            remove_gap_at = Some(pos);
                        }
                    } else if ui
                        .small_button("+Gap")
                        .on_hover_text("Insert missing track gap here")
                        .clicked()
                    {
                        insert_gap_at = Some(pos);
                    }
                    let row_lbl = ui.label(format!("{local_name}  ->  {mb_label}"));
                    if let (Some(lt), Some(rt)) = (local_track, mb_tr_opt) {
                        row_lbl.on_hover_ui(|ui| {
                            ui.label(format!(
                                "Title: \"{}\" -> \"{}\"\nArtist: \"{}\" -> \"{}\"\nTrack: \"{}\" -> \"{:02}\"",
                                lt.current_tags.title,
                                rt.title,
                                lt.current_tags.artist,
                                rt.artist,
                                lt.current_tags.track,
                                rt.position
                            ));
                        });
                    }
                    if mb_idx < detail.tracks.len() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    mb_idx + 1 < detail.tracks.len(),
                                    egui::Button::new("v").small(),
                                )
                                .on_hover_text("Move server track down")
                                .clicked()
                            {
                                server_swap = Some((mb_idx, mb_idx + 1));
                            }
                            if ui
                                .add_enabled(mb_idx > 0, egui::Button::new("^").small())
                                .on_hover_text("Move server track up")
                                .clicked()
                            {
                                server_swap = Some((mb_idx, mb_idx - 1));
                            }
                        });
                    }
                });
            }
        });

    if let Some((a, b)) = swap_pair {
        online.local_track_ids.swap(a, b);
    }
    if let Some((a, b)) = server_swap
        && let Some(ref mut det) = online.selected_detail
        && a < det.tracks.len()
        && b < det.tracks.len()
    {
        det.tracks.swap(a, b);
    }
    if let Some(pos) = insert_gap_at {
        online.local_track_ids.insert(pos, None);
    }
    if let Some(pos) = remove_gap_at {
        online.local_track_ids.remove(pos);
    }
}

