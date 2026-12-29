use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::{CoverArt, Track};
use crate::core::online_match::{auto_align_by_duration, auto_align_by_title};
use crate::core::workspace::WorkspaceState;
use crate::ui::cover_preview::load_cover_texture_from_bytes;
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

fn format_ms(ms: Option<u64>) -> String {
    match ms {
        Some(m) => {
            let secs = m / 1000;
            format!("{:02}:{:02}", secs / 60, secs % 60)
        }
        None => "--:--".to_string(),
    }
}

pub(super) fn render_adjust_tags_view(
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

    ui.strong("Adjust tag information");
    ui.add_space(4.0);

    let max_offset = detail.tracks.len().saturating_sub(1);
    online.track_offset = online.track_offset.min(max_offset);

    let row_count = online
        .local_track_ids
        .len()
        .max(detail.tracks.len().saturating_sub(online.track_offset));
    if online.selected_match_pos >= row_count && row_count > 0 {
        online.selected_match_pos = row_count - 1;
    }

    let selected_server_tr = detail
        .tracks
        .get(online.selected_match_pos + online.track_offset);

    // Top 3-column metadata inspection & selection (Title | Album | Cover)
    ui.horizontal(|ui| {
        let total_w = ui.available_width();
        let cover_col_w = 152.0;
        let title_col_w = ((total_w - cover_col_w - 24.0) * 0.42).max(200.0);
        let album_col_w = (total_w - cover_col_w - title_col_w - 24.0).max(220.0);

        // 1) Metadata Title (for currently highlighted track)
        ui.vertical(|ui| {
            ui.set_width(title_col_w);
            ui.label(egui::RichText::new("Metadata Title").small().strong());
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(title_col_w - 12.0);
                ui.set_min_height(155.0);
                krate_scroll_vertical(ui, "meta_title_scroll", Some(155.0), |ui| {
                    if online.cover_only_mode {
                        ui.label(
                            egui::RichText::new("(Cover-only mode)")
                                .color(ui.visuals().weak_text_color()),
                        );
                        return;
                    }
                    let Some(tr) = selected_server_tr else {
                        ui.label(
                            egui::RichText::new("Select a track row below")
                                .color(ui.visuals().weak_text_color()),
                        );
                        return;
                    };
                    egui::Grid::new("meta_title_grid")
                        .num_columns(2)
                        .spacing([8.0, 3.0])
                        .show(ui, |ui| {
                            ui.checkbox(&mut online.import_fields.track, "TRACK");
                            ui.label(format!("{:02}/{:02}", tr.position, tr.total_in_disc));
                            ui.end_row();

                            ui.checkbox(&mut online.import_fields.title, "TITLE");
                            ui.label(&tr.title);
                            ui.end_row();

                            if !tr.artist.is_empty() {
                                ui.checkbox(&mut online.import_fields.artist, "ARTIST");
                                ui.label(&tr.artist);
                                ui.end_row();
                            }
                            if !tr.isrc.is_empty() {
                                ui.checkbox(&mut online.import_fields.ids_and_isrc, "ISRC");
                                ui.label(&tr.isrc);
                                ui.end_row();
                            }
                        });
                });
            });
        });

        // 2) Metadata Album
        ui.vertical(|ui| {
            ui.set_width(album_col_w);
            ui.label(egui::RichText::new("Metadata Album").small().strong());
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(album_col_w - 12.0);
                ui.set_min_height(155.0);
                krate_scroll_vertical(ui, "meta_album_scroll", Some(155.0), |ui| {
                    if online.cover_only_mode {
                        ui.label(
                            egui::RichText::new("(Cover-only mode)")
                                .color(ui.visuals().weak_text_color()),
                        );
                        return;
                    }
                    egui::Grid::new("meta_album_grid")
                        .num_columns(2)
                        .spacing([8.0, 3.0])
                        .show(ui, |ui| {
                            ui.checkbox(&mut online.import_fields.album, "ALBUM");
                            ui.label(&detail.title);
                            ui.end_row();

                            if !detail.artist.is_empty() {
                                ui.checkbox(&mut online.import_fields.album_artist, "ALBUMARTIST");
                                ui.label(&detail.artist);
                                ui.end_row();
                            }
                            ui.checkbox(
                                &mut online.import_fields.disc,
                                "DISCNUMBER",
                            );
                            ui.label(format!("total {}", detail.disc_total));
                            ui.end_row();

                            if !detail.genre.is_empty() {
                                ui.checkbox(&mut online.import_fields.genre, "GENRE");
                                ui.label(&detail.genre);
                                ui.end_row();
                            }
                            if !detail.label.is_empty() {
                                ui.checkbox(&mut online.import_fields.label_catno, "PUBLISHER");
                                ui.label(&detail.label);
                                ui.end_row();
                            }
                            if !detail.catalog_no.is_empty() {
                                ui.checkbox(&mut online.import_fields.label_catno, "CATALOGNUMBER");
                                ui.label(&detail.catalog_no);
                                ui.end_row();
                            }
                            if !detail.barcode.is_empty() {
                                ui.checkbox(&mut online.import_fields.release_meta, "BARCODE / UPC");
                                ui.label(&detail.barcode);
                                ui.end_row();
                            }
                            if !detail.country.is_empty() {
                                ui.checkbox(&mut online.import_fields.release_meta, "COUNTRY");
                                ui.label(&detail.country);
                                ui.end_row();
                            }
                            if !detail.release_type.is_empty() {
                                ui.checkbox(&mut online.import_fields.release_meta, "RELEASETYPE");
                                ui.label(&detail.release_type);
                                ui.end_row();
                            }
                            if !detail.year.is_empty() {
                                ui.checkbox(&mut online.import_fields.year, "YEAR");
                                ui.label(&detail.year);
                                ui.end_row();
                            }
                            if !detail.mb_album_id.is_empty() || !detail.credits.is_empty() {
                                ui.checkbox(&mut online.import_fields.ids_and_isrc, "IDS / CREDITS");
                                let info = if !detail.mb_album_id.is_empty() {
                                    detail.mb_album_id.as_str()
                                } else {
                                    "Release credits"
                                };
                                ui.label(info);
                                ui.end_row();
                            }
                        });
                });
            });
        });

        // 3) Cover preview + checkbox
        ui.vertical(|ui| {
            ui.set_width(cover_col_w);
            ui.label(egui::RichText::new("Cover").small().strong());
            let tex_id_key = format!("{}_{cov_idx}", detail.id);
            if let Some(art) = &active_cover {
                if let Some(tex_id) = ensure_mb_cover_texture(online, ctx, art, &tex_id_key) {
                    let img_resp = ui
                        .add(
                            egui::Image::new((tex_id, egui::vec2(128.0, 128.0)))
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text("Click to zoom cover preview");
                    if img_resp.clicked() {
                        online.cover_zoom_open = true;
                    }
                }
                let cov_lbl = format!(
                    "{}x{}, {} KB",
                    art.width.unwrap_or(0),
                    art.height.unwrap_or(0),
                    art.size_kb()
                );
                if ui.checkbox(&mut online.apply_cover, cov_lbl).changed() {
                    online.import_fields.cover = online.apply_cover;
                }
                if covers_clone.len() > 1 {
                    ui.horizontal(|ui| {
                        if ui.small_button("<").clicked() {
                            online.cover_preview_idx = if cov_idx == 0 {
                                covers_clone.len() - 1
                            } else {
                                cov_idx - 1
                            };
                        }
                        ui.label(
                            egui::RichText::new(format!("{}/{}", cov_idx + 1, covers_clone.len()))
                                .small(),
                        );
                        if ui.small_button(">").clicked() {
                            online.cover_preview_idx = (cov_idx + 1) % covers_clone.len();
                        }
                    });
                }
            } else {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(128.0, 128.0));
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new(s.lbl_mb_no_cover)
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        );
                    });
                });
            }
        });
    });

    ui.add_space(6.0);
    ui.label(egui::RichText::new("Tracks").small().strong());

    let local_len = online.local_track_ids.len();
    let mut swap_pair: Option<(usize, usize)> = None;
    let mut insert_gap_at: Option<usize> = None;
    let mut remove_gap_at: Option<usize> = None;

    ui.horizontal(|ui| {
        let total_w = ui.available_width();
        let btns_w = 104.0;
        let pane_w = ((total_w - btns_w - 16.0) * 0.5).max(220.0);

        // Left pane: Server Tracks
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(pane_w);
            ui.set_min_height(190.0);
            krate_scroll_vertical(ui, "adjust_server_tracks_scroll", Some(190.0), |ui| {
                egui::Grid::new("adjust_server_tracks_grid")
                    .striped(true)
                    .num_columns(3)
                    .spacing([10.0, 3.0])
                    .show(ui, |ui| {
                        ui.strong("Track");
                        ui.strong("Title");
                        ui.strong("Length");
                        ui.end_row();
                        for pos in 0..row_count {
                            let mb_idx = pos + online.track_offset;
                            let selected = online.selected_match_pos == pos;
                            if let Some(tr) = detail.tracks.get(mb_idx) {
                                let tnum = format!("{}/{:02}", tr.position, tr.total_in_disc);
                                if ui.selectable_label(selected, tnum).clicked() {
                                    online.selected_match_pos = pos;
                                }
                                if ui.selectable_label(selected, &tr.title).clicked() {
                                    online.selected_match_pos = pos;
                                }
                                ui.label(egui::RichText::new(format_ms(tr.length_ms)).monospace());
                            } else {
                                ui.label("-");
                                ui.label(
                                    egui::RichText::new(s.lbl_mb_unmatched_track)
                                        .color(ui.visuals().weak_text_color()),
                                );
                                ui.label("");
                            }
                            ui.end_row();
                        }
                    });
            });
        });

        // Right pane: Local Files
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(pane_w);
            ui.set_min_height(190.0);
            krate_scroll_vertical(ui, "adjust_local_tracks_scroll", Some(190.0), |ui| {
                egui::Grid::new("adjust_local_tracks_grid")
                    .striped(true)
                    .num_columns(2)
                    .spacing([10.0, 3.0])
                    .show(ui, |ui| {
                        ui.strong("Length");
                        ui.strong("Filename");
                        ui.end_row();
                        for pos in 0..row_count {
                            let selected = online.selected_match_pos == pos;
                            let local_opt = online.local_track_ids.get(pos).copied().flatten();
                            if let Some(tr) = local_opt.and_then(|id| ws.track_by_id(id)) {
                                ui.label(
                                    egui::RichText::new(tr.properties.formatted_duration())
                                        .monospace(),
                                );
                                if ui.selectable_label(selected, &tr.file_name).clicked() {
                                    online.selected_match_pos = pos;
                                }
                            } else {
                                ui.label("");
                                let lbl = if pos < local_len {
                                    "— (gap / skip) —"
                                } else {
                                    ""
                                };
                                if ui
                                    .selectable_label(
                                        selected,
                                        egui::RichText::new(lbl)
                                            .color(ui.visuals().weak_text_color()),
                                    )
                                    .clicked()
                                {
                                    online.selected_match_pos = pos;
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
        });

        // Far right alignment buttons
        ui.vertical(|ui| {
            ui.set_width(btns_w);
            ui.spacing_mut().item_spacing.y = 4.0;
            let pos = online.selected_match_pos;
            let can_up = pos > 0 && pos < local_len;
            let can_down = pos + 1 < local_len;
            if ui
                .add_enabled(can_up, egui::Button::new("Move up").min_size(egui::vec2(96.0, 22.0)))
                .clicked()
            {
                swap_pair = Some((pos, pos - 1));
                online.selected_match_pos = pos - 1;
            }
            if ui
                .add_enabled(
                    can_down,
                    egui::Button::new("Move down").min_size(egui::vec2(96.0, 22.0)),
                )
                .clicked()
            {
                swap_pair = Some((pos, pos + 1));
                online.selected_match_pos = pos + 1;
            }
            ui.add_space(4.0);
            if ui
                .add(egui::Button::new("Align Length").min_size(egui::vec2(96.0, 22.0)))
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
                .add(egui::Button::new("Align Title").min_size(egui::vec2(96.0, 22.0)))
                .on_hover_text("Sort local tracks to match release titles")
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
            if pos < local_len {
                let is_gap = online.local_track_ids[pos].is_none();
                if is_gap {
                    if ui
                        .add(egui::Button::new("Remove gap").min_size(egui::vec2(96.0, 22.0)))
                        .clicked()
                    {
                        remove_gap_at = Some(pos);
                    }
                } else if ui
                    .add(egui::Button::new("Insert gap").min_size(egui::vec2(96.0, 22.0)))
                    .on_hover_text("Insert missing track gap here")
                    .clicked()
                {
                    insert_gap_at = Some(pos);
                }
            }
        });
    });

    if let Some((a, b)) = swap_pair {
        online.local_track_ids.swap(a, b);
    }
    if let Some(pos) = insert_gap_at {
        online.local_track_ids.insert(pos, None);
    }
    if let Some(pos) = remove_gap_at {
        online.local_track_ids.remove(pos);
    }
}
