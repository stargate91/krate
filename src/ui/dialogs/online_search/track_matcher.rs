use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::{CoverArt, Track};
use crate::core::online_match::{
    align_slots_by_duration, align_slots_by_title, grouped_release_credits,
};
use crate::core::workspace::WorkspaceState;
use crate::ui::cover_preview::load_cover_texture_from_bytes;
use crate::ui::scrollbar::krate_scroll_vertical_fill;

use super::{OnlineSearchDialogState, left_cell_label, left_cell_selectable};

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

    while online.local_track_ids.len() > detail.tracks.len()
        && online.local_track_ids.last() == Some(&None)
    {
        online.local_track_ids.pop();
    }
    if online.local_track_ids.len() < detail.tracks.len() {
        online.local_track_ids.resize(detail.tracks.len(), None);
    }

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
    let top_row_h = 172.0;
    let total_w = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    let cover_col_w = 148.0;
    let meta_total_w = (total_w - cover_col_w - gap * 2.0 - 4.0).max(380.0);
    let title_col_w = (meta_total_w * 0.44).floor();
    let album_col_w = (meta_total_w - title_col_w).floor();

    ui.horizontal_top(|ui| {
        // 1) Metadata Title (for currently highlighted track)
        ui.allocate_ui_with_layout(
            egui::vec2(title_col_w, top_row_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.label(egui::RichText::new("Metadata Title").small().strong());
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let inner_w = ui.available_width();
                    let inner_h = ui.available_height().max(136.0);
                    ui.set_min_size(egui::vec2(inner_w, inner_h));
                    krate_scroll_vertical_fill(ui, "meta_title_scroll", inner_h, |ui| {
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
                        let val_w = (ui.available_width() - 104.0).max(80.0);
                        egui::Grid::new("meta_title_grid")
                            .num_columns(2)
                            .spacing([8.0, 3.0])
                            .show(ui, |ui| {
                                ui.checkbox(&mut online.import_fields.track, "TRACK");
                                left_cell_label(
                                    ui,
                                    val_w,
                                    18.0,
                                    format!("{:02}/{:02}", tr.position, tr.total_in_disc),
                                );
                                ui.end_row();

                                ui.checkbox(&mut online.import_fields.title, "TITLE");
                                left_cell_label(ui, val_w, 18.0, &tr.title);
                                ui.end_row();

                                if !tr.artist.is_empty() {
                                    ui.checkbox(&mut online.import_fields.artist, "ARTIST");
                                    left_cell_label(ui, val_w, 18.0, &tr.artist);
                                    ui.end_row();
                                }
                                if !tr.isrc.is_empty() {
                                    ui.checkbox(&mut online.import_fields.isrc, "ISRC");
                                    left_cell_label(ui, val_w, 18.0, &tr.isrc);
                                    ui.end_row();
                                }
                                if !tr.recording_id.is_empty() || !tr.track_mbid.is_empty() {
                                    let mb_id = if !tr.recording_id.is_empty() {
                                        &tr.recording_id
                                    } else {
                                        &tr.track_mbid
                                    };
                                    ui.checkbox(&mut online.import_fields.mb_track_id, "MB_TRACKID");
                                    left_cell_label(ui, val_w, 18.0, mb_id);
                                    ui.end_row();
                                }
                            });
                    });
                });
            },
        );

        // 2) Metadata Album
        ui.allocate_ui_with_layout(
            egui::vec2(album_col_w, top_row_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.label(egui::RichText::new("Metadata Album").small().strong());
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let inner_w = ui.available_width();
                    let inner_h = ui.available_height().max(136.0);
                    ui.set_min_size(egui::vec2(inner_w, inner_h));
                    krate_scroll_vertical_fill(ui, "meta_album_scroll", inner_h, |ui| {
                        if online.cover_only_mode {
                            ui.label(
                                egui::RichText::new("(Cover-only mode)")
                                    .color(ui.visuals().weak_text_color()),
                            );
                            return;
                        }
                        let val_w = (ui.available_width() - 156.0).max(80.0);
                        egui::Grid::new("meta_album_grid")
                            .num_columns(2)
                            .spacing([8.0, 3.0])
                            .show(ui, |ui| {
                                ui.checkbox(&mut online.import_fields.album, "ALBUM");
                                left_cell_label(ui, val_w, 18.0, &detail.title);
                                ui.end_row();

                                if !detail.artist.is_empty() {
                                    ui.checkbox(&mut online.import_fields.album_artist, "ALBUMARTIST");
                                    left_cell_label(ui, val_w, 18.0, &detail.artist);
                                    ui.end_row();
                                }
                                ui.checkbox(&mut online.import_fields.disc, "DISCNUMBER");
                                left_cell_label(ui, val_w, 18.0, format!("total {}", detail.disc_total));
                                ui.end_row();

                                if !detail.genre.is_empty() {
                                    ui.checkbox(&mut online.import_fields.genre, "GENRE");
                                    left_cell_label(ui, val_w, 18.0, &detail.genre);
                                    ui.end_row();
                                }
                                if !detail.label.is_empty() {
                                    ui.checkbox(&mut online.import_fields.publisher, "PUBLISHER");
                                    left_cell_label(ui, val_w, 18.0, &detail.label);
                                    ui.end_row();
                                }
                                if !detail.catalog_no.is_empty() {
                                    ui.checkbox(&mut online.import_fields.catalog_number, "CATALOGNUMBER");
                                    left_cell_label(ui, val_w, 18.0, &detail.catalog_no);
                                    ui.end_row();
                                }
                                if !detail.barcode.is_empty() {
                                    ui.checkbox(&mut online.import_fields.barcode, "BARCODE / UPC");
                                    left_cell_label(ui, val_w, 18.0, &detail.barcode);
                                    ui.end_row();
                                }
                                if !detail.country.is_empty() {
                                    ui.checkbox(&mut online.import_fields.country, "COUNTRY");
                                    left_cell_label(ui, val_w, 18.0, &detail.country);
                                    ui.end_row();
                                }
                                if !detail.release_type.is_empty() {
                                    ui.checkbox(&mut online.import_fields.release_type, "RELEASETYPE");
                                    left_cell_label(ui, val_w, 18.0, &detail.release_type);
                                    ui.end_row();
                                }
                                if !detail.year.is_empty() {
                                    ui.checkbox(&mut online.import_fields.year, "YEAR");
                                    left_cell_label(ui, val_w, 18.0, &detail.year);
                                    ui.end_row();
                                }
                                if !detail.release_date.is_empty() {
                                    ui.checkbox(&mut online.import_fields.release_time, "RELEASETIME");
                                    left_cell_label(ui, val_w, 18.0, &detail.release_date);
                                    ui.end_row();
                                }
                                if !detail.discogs_release_id.is_empty() {
                                    ui.checkbox(
                                        &mut online.import_fields.discogs_release_id,
                                        "DISCOGS_RELEASE_ID",
                                    );
                                    left_cell_label(ui, val_w, 18.0, &detail.discogs_release_id);
                                    ui.end_row();
                                }
                                if !detail.release_url.is_empty() {
                                    let url_lbl = if detail.discogs_release_id.is_empty() {
                                        "WWW"
                                    } else {
                                        "DISCOGS_URL"
                                    };
                                    ui.checkbox(&mut online.import_fields.release_url, url_lbl);
                                    left_cell_label(ui, val_w, 18.0, &detail.release_url);
                                    ui.end_row();
                                }
                                if !detail.mb_album_id.is_empty() {
                                    ui.checkbox(&mut online.import_fields.mb_album_id, "MUSICBRAINZ_ALBUMID");
                                    left_cell_label(ui, val_w, 18.0, &detail.mb_album_id);
                                    ui.end_row();
                                }
                                if !detail.mb_artist_id.is_empty() {
                                    ui.checkbox(&mut online.import_fields.mb_artist_id, "MUSICBRAINZ_ARTISTID");
                                    left_cell_label(ui, val_w, 18.0, &detail.mb_artist_id);
                                    ui.end_row();
                                }
                                if !detail.release_group_id.is_empty() {
                                    ui.checkbox(
                                        &mut online.import_fields.mb_release_group_id,
                                        "MUSICBRAINZ_RELEASEGROUPID",
                                    );
                                    left_cell_label(ui, val_w, 18.0, &detail.release_group_id);
                                    ui.end_row();
                                }
                                for (cred_key, cred_val) in grouped_release_credits(&detail) {
                                    let mut enabled = online.import_fields.is_credit_enabled(&cred_key);
                                    if ui.checkbox(&mut enabled, &cred_key).changed() {
                                        online.import_fields.set_credit_enabled(&cred_key, enabled);
                                    }
                                    left_cell_label(ui, val_w, 18.0, &cred_val);
                                    ui.end_row();
                                }
                            });
                    });
                });
            },
        );

        // 3) Cover preview + checkbox
        ui.allocate_ui_with_layout(
            egui::vec2(cover_col_w, top_row_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.label(egui::RichText::new("Cover").small().strong());
                let tex_id_key = format!("{}_{cov_idx}", detail.id);
                if let Some(art) = &active_cover {
                    if let Some(tex_id) = ensure_mb_cover_texture(online, ctx, art, &tex_id_key) {
                        let img_resp = ui
                            .add(
                                egui::Image::new((tex_id, egui::vec2(124.0, 124.0)))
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
                        ui.set_min_size(egui::vec2(124.0, 124.0));
                        ui.centered_and_justified(|ui| {
                            ui.label(
                                egui::RichText::new(s.lbl_mb_no_cover)
                                    .small()
                                    .color(ui.visuals().weak_text_color()),
                            );
                        });
                    });
                }
            },
        );
    });

    ui.add_space(6.0);
    ui.label(egui::RichText::new("Tracks").small().strong());

    let local_len = online.local_track_ids.len();
    let mut swap_pair: Option<(usize, usize)> = None;
    let mut insert_gap_at: Option<usize> = None;
    let mut remove_gap_at: Option<usize> = None;

    let tracks_row_h = (ui.available_height() - 46.0).clamp(210.0, 460.0);
    let btns_w = 100.0;
    let panes_total_w = (total_w - btns_w - gap * 2.0 - 4.0).max(420.0);
    let left_pane_w = (panes_total_w * 0.5).floor();
    let right_pane_w = (panes_total_w - left_pane_w).floor();

    ui.horizontal_top(|ui| {
        // Left pane: Server Tracks
        ui.allocate_ui_with_layout(
            egui::vec2(left_pane_w, tracks_row_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let inner_w = ui.available_width();
                    let inner_h = ui.available_height().max(180.0);
                    ui.set_min_size(egui::vec2(inner_w, inner_h));
                    krate_scroll_vertical_fill(ui, "adjust_server_tracks_scroll", inner_h, |ui| {
                        let grid_w = (ui.available_width() - 8.0).max(200.0);
                        let trk_w = 48.0;
                        let len_w = 48.0;
                        let title_w = (grid_w - trk_w - len_w - 24.0).max(100.0);
                        egui::Grid::new("adjust_server_tracks_grid")
                            .striped(true)
                            .num_columns(3)
                            .spacing([8.0, 3.0])
                            .show(ui, |ui| {
                                left_cell_label(ui, trk_w, 18.0, egui::RichText::new("Track").strong());
                                left_cell_label(ui, title_w, 18.0, egui::RichText::new("Title").strong());
                                left_cell_label(ui, len_w, 18.0, egui::RichText::new("Length").strong());
                                ui.end_row();
                                for pos in 0..row_count {
                                    let mb_idx = pos + online.track_offset;
                                    let selected = online.selected_match_pos == pos;
                                    if let Some(tr) = detail.tracks.get(mb_idx) {
                                        let tnum = format!("{}/{:02}", tr.position, tr.total_in_disc);
                                        if left_cell_selectable(ui, trk_w, 19.0, selected, tnum).clicked() {
                                            online.selected_match_pos = pos;
                                        }
                                        if left_cell_selectable(ui, title_w, 19.0, selected, &tr.title).clicked() {
                                            online.selected_match_pos = pos;
                                        }
                                        left_cell_label(
                                            ui,
                                            len_w,
                                            19.0,
                                            egui::RichText::new(format_ms(tr.length_ms)).monospace(),
                                        );
                                    } else {
                                        left_cell_label(ui, trk_w, 19.0, "-");
                                        left_cell_label(
                                            ui,
                                            title_w,
                                            19.0,
                                            egui::RichText::new(s.lbl_mb_unmatched_track)
                                                .color(ui.visuals().weak_text_color()),
                                        );
                                        left_cell_label(ui, len_w, 19.0, "");
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                });
            },
        );

        // Right pane: Local Files
        ui.allocate_ui_with_layout(
            egui::vec2(right_pane_w, tracks_row_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    let inner_w = ui.available_width();
                    let inner_h = ui.available_height().max(180.0);
                    ui.set_min_size(egui::vec2(inner_w, inner_h));
                    krate_scroll_vertical_fill(ui, "adjust_local_tracks_scroll", inner_h, |ui| {
                        let grid_w = (ui.available_width() - 8.0).max(200.0);
                        let len_w = 50.0;
                        let name_w = (grid_w - len_w - 16.0).max(120.0);
                        egui::Grid::new("adjust_local_tracks_grid")
                            .striped(true)
                            .num_columns(2)
                            .spacing([8.0, 3.0])
                            .show(ui, |ui| {
                                left_cell_label(ui, len_w, 18.0, egui::RichText::new("Length").strong());
                                left_cell_label(ui, name_w, 18.0, egui::RichText::new("Filename").strong());
                                ui.end_row();
                                for pos in 0..row_count {
                                    let selected = online.selected_match_pos == pos;
                                    let local_opt = online.local_track_ids.get(pos).copied().flatten();
                                    if let Some(tr) = local_opt.and_then(|id| ws.track_by_id(id)) {
                                        left_cell_label(
                                            ui,
                                            len_w,
                                            19.0,
                                            egui::RichText::new(tr.properties.formatted_duration())
                                                .monospace(),
                                        );
                                        if left_cell_selectable(
                                            ui,
                                            name_w,
                                            19.0,
                                            selected,
                                            &tr.file_name,
                                        )
                                        .clicked()
                                        {
                                            online.selected_match_pos = pos;
                                        }
                                    } else {
                                        left_cell_label(ui, len_w, 19.0, "");
                                        let lbl = if pos < local_len { "—" } else { "" };
                                        if left_cell_selectable(
                                            ui,
                                            name_w,
                                            19.0,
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
            },
        );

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
                online.local_track_ids = align_slots_by_duration(&local_refs, slice);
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
                online.local_track_ids = align_slots_by_title(&local_refs, slice);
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
        if online.local_track_ids.len() > detail.tracks.len()
            && online.local_track_ids.last() == Some(&None)
        {
            online.local_track_ids.pop();
        }
    }
    if let Some(pos) = remove_gap_at {
        online.local_track_ids.remove(pos);
    }
}
