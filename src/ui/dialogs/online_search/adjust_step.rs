use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::CoverArt;
use crate::core::online_match::grouped_release_credits;
use crate::core::online_types::{MbReleaseDetail, OnlineImportFields, OnlineProvider};
use crate::ui::cover_preview::load_cover_texture_from_bytes;
use crate::ui::dialogs::{dialog_bottom_panel, dialog_footer};
use crate::ui::scrollbar::krate_scroll_vertical_fill;
use crate::ui::{ActiveDialog, KrateApp};

use super::results_step::dispatch_fetch_release;
use super::state::{OnlineSearchDialogState, OnlineSearchStep};
use super::track_matcher::render_track_matcher_panes;
use super::left_cell_label;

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

pub(super) fn render_step_adjust_tags(
    app: &mut KrateApp,
    s: &Strings,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    should_apply_release: &mut bool,
) {
    let target_count = app.dialogs.online.local_track_ids.iter().flatten().count();
    let can_apply = app.dialogs.online.selected_detail.is_some() && target_count > 0;
    let mut go_back = false;
    let mut fetch_all_covers_now = false;
    let can_fetch_all = !app.dialogs.online.loading
        && matches!(
            app.dialogs.online.provider,
            OnlineProvider::MusicBrainz | OnlineProvider::AcoustId | OnlineProvider::Discogs
        )
        && app.dialogs.online.selected_detail.is_some();

    dialog_bottom_panel(ui, "online_adjust_footer", |ui| {
        if app.dialogs.online.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(s.lbl_mb_loading);
            });
        }
        if let Some(err) = &app.dialogs.online.error {
            ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ctx).danger));
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.menu_button("Utils", |ui| {
                if ui.button("Select all metadata fields").clicked() {
                    app.dialogs.online.import_fields = OnlineImportFields::all(true);
                    app.dialogs.online.apply_cover = true;
                    ui.close();
                }
                if ui.button("Unselect all metadata fields").clicked() {
                    app.dialogs.online.import_fields = OnlineImportFields::all(false);
                    app.dialogs.online.apply_cover = false;
                    ui.close();
                }
                ui.separator();
                ui.checkbox(&mut app.dialogs.online.cover_only_mode, "Cover-only mode");
                if can_fetch_all && ui.button("Fetch all covers for this release").clicked() {
                    fetch_all_covers_now = true;
                    ui.close();
                }
            });

            if let Some(url) = app
                .dialogs
                .online
                .selected_detail
                .as_ref()
                .map(|d| d.release_url.trim())
                .filter(|u| !u.is_empty())
            {
                let link_lbl = format!("This album on {}", app.dialogs.online.provider.label());
                ui.hyperlink_to(link_lbl, url);
            }

            dialog_footer(ui, |ui| {
                if ui.button(s.btn_cancel).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
                if ui.add_enabled(can_apply, egui::Button::new("OK")).clicked() {
                    *should_apply_release = true;
                }
                if ui.button("< Back").clicked() {
                    go_back = true;
                }
            });
        });
    });

    let Some(detail) = app.dialogs.online.selected_detail.clone() else {
        ui.label(s.lbl_mb_select_release);
        if go_back {
            app.dialogs.online.error = None;
            app.dialogs.online.step = OnlineSearchStep::ResultsList;
        }
        return;
    };

    ui.strong("Adjust tag information");
    ui.add_space(4.0);

    let row_count = app.dialogs.online.sync_matcher_slots(detail.tracks.len());
    render_metadata_and_cover_panel(&mut app.dialogs.online, &detail, s, ctx, ui);

    ui.add_space(6.0);
    ui.label(egui::RichText::new("Tracks").small().strong());
    render_track_matcher_panes(&mut app.dialogs.online, &app.ws, &detail, row_count, s, ui);

    if go_back {
        app.dialogs.online.error = None;
        app.dialogs.online.step = OnlineSearchStep::ResultsList;
    } else if fetch_all_covers_now {
        dispatch_fetch_release(app, detail.id, true);
    }
}

fn render_metadata_and_cover_panel(
    online: &mut OnlineSearchDialogState,
    detail: &MbReleaseDetail,
    s: &Strings,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
) {
    let covers_clone = online.covers.clone();
    if online.cover_preview_idx >= covers_clone.len() {
        online.cover_preview_idx = 0;
    }
    let cov_idx = online.cover_preview_idx;
    let active_cover = covers_clone.get(cov_idx).cloned();
    let selected_server_tr = detail
        .tracks
        .get(online.selected_match_pos + online.track_offset);

    let top_row_h = 172.0;
    let total_w = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    let cover_col_w = 148.0;
    let meta_total_w = (total_w - cover_col_w - gap * 2.0 - 4.0).max(380.0);
    let title_col_w = (meta_total_w * 0.44).floor();
    let album_col_w = (meta_total_w - title_col_w).floor();

    ui.horizontal_top(|ui| {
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
                                for (cred_key, cred_val) in grouped_release_credits(detail) {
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
}

