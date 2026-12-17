use eframe::egui;

use crate::core::model::{CoverArt, CoverEdit};
use crate::core::musicbrainz::auto_align_by_duration;
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

fn ensure_mb_cover_texture(
    app: &mut KrateApp,
    ctx: &egui::Context,
    art: &CoverArt,
    mbid: &str,
) -> Option<egui::TextureId> {
    if let Some((cached_id, tex)) = &app.dialogs.mb_cover_texture
        && cached_id == mbid
    {
        return Some(tex.id());
    }
    let img = image::load_from_memory(&art.data).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, &img.into_raw());
    let tex = ctx.load_texture(
        format!("mb_cover_{mbid}"),
        color_img,
        egui::TextureOptions::LINEAR,
    );
    let id = tex.id();
    app.dialogs.mb_cover_texture = Some((mbid.to_string(), tex));
    Some(id)
}

pub fn show_musicbrainz_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut should_apply_release = false;

    egui::Window::new(s.dlg_mb_title)
        .open(&mut open)
        .default_width(860.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(s.lbl_artist);
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.mb_artist_query)
                        .desired_width(170.0),
                );
                ui.label(s.lbl_album_barcode);
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.mb_album_query)
                        .desired_width(200.0)
                        .hint_text(s.hint_album_barcode),
                );
                ui.checkbox(&mut app.dialogs.mb_fetch_cover, s.lbl_fetch_cover);
                if ui
                    .add_enabled(!app.dialogs.mb_loading, egui::Button::new(s.btn_search))
                    .clicked()
                {
                    app.dialogs.mb_loading = true;
                    app.dialogs.mb_error = None;
                    app.dialogs.mb_selected_detail = None;
                    app.dialogs.mb_cover = None;
                    app.dialogs.mb_cover_texture = None;
                    app.worker.send(WorkerCommand::SearchMusicBrainz {
                        artist: app.dialogs.mb_artist_query.clone(),
                        album: app.dialogs.mb_album_query.clone(),
                    });
                }
            });

            if app.dialogs.mb_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(s.lbl_mb_loading);
                });
            }
            if let Some(err) = &app.dialogs.mb_error {
                ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
            }

            ui.separator();

            ui.columns(2, |cols| {
                cols[0].strong(s.lbl_mb_results);
                egui::ScrollArea::vertical()
                    .id_salt("mb_results_scroll")
                    .max_height(300.0)
                    .show(&mut cols[0], |ui| {
                        let mut fetch_id: Option<String> = None;
                        for rel in &app.dialogs.mb_results {
                            let selected = app
                                .dialogs
                                .mb_selected_detail
                                .as_ref()
                                .is_some_and(|d| d.id == rel.id);
                            let label = format!(
                                "[{}%] {} - {} ({} {}) [{} tracks]",
                                rel.score,
                                rel.artist,
                                rel.title,
                                rel.date,
                                rel.country,
                                rel.track_count
                            );
                            if ui.selectable_label(selected, label).clicked() {
                                fetch_id = Some(rel.id.clone());
                            }
                        }
                        if let Some(mbid) = fetch_id {
                            app.dialogs.mb_loading = true;
                            app.dialogs.mb_error = None;
                            app.dialogs.mb_track_offset = 0;
                            app.dialogs.mb_cover_texture = None;
                            app.worker.send(WorkerCommand::FetchMusicBrainzRelease {
                                mbid,
                                fetch_cover: app.dialogs.mb_fetch_cover,
                            });
                        }
                    });

                cols[1].strong(s.lbl_mb_matching);
                if let Some(detail) = app.dialogs.mb_selected_detail.clone() {
                    let cover_clone = app.dialogs.mb_cover.clone();
                    cols[1].horizontal(|ui| {
                        if let Some(art) = &cover_clone
                            && let Some(tex_id) = ensure_mb_cover_texture(app, ctx, art, &detail.id)
                        {
                            ui.image((tex_id, egui::vec2(72.0, 72.0)));
                        }
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} - {} ({})",
                                    detail.artist, detail.title, detail.year
                                ))
                                .strong(),
                            );
                            if let Some(art) = &cover_clone {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Cover Art Archive: {}x{} px ({} KB)",
                                        art.width.unwrap_or(0),
                                        art.height.unwrap_or(0),
                                        art.size_kb()
                                    ))
                                    .small(),
                                );
                                ui.checkbox(&mut app.dialogs.mb_apply_cover, s.lbl_mb_embed_cover);
                            } else if app.dialogs.mb_fetch_cover {
                                ui.label(
                                    egui::RichText::new(s.lbl_mb_no_cover)
                                        .small()
                                        .color(ui.visuals().weak_text_color()),
                                );
                            }
                        });
                    });

                    let max_offset = detail.tracks.len().saturating_sub(1);
                    cols[1].horizontal(|ui| {
                        ui.label(s.lbl_mb_offset);
                        ui.add(
                            egui::DragValue::new(&mut app.dialogs.mb_track_offset)
                                .range(0..=max_offset),
                        );
                        if ui
                            .button(s.btn_mb_auto_align)
                            .on_hover_text(s.tip_mb_auto_align)
                            .clicked()
                        {
                            let local_refs: Vec<&crate::core::model::Track> = app
                                .dialogs
                                .mb_local_track_ids
                                .iter()
                                .filter_map(|id| {
                                    app.track_index_by_id.get(id).map(|&i| &app.tracks[i])
                                })
                                .collect();
                            let slice = detail
                                .tracks
                                .get(app.dialogs.mb_track_offset..)
                                .unwrap_or(&detail.tracks);
                            app.dialogs.mb_local_track_ids =
                                auto_align_by_duration(&local_refs, slice);
                        }
                    });

                    cols[1].separator();
                    let local_len = app.dialogs.mb_local_track_ids.len();
                    let mut swap_pair: Option<(usize, usize)> = None;

                    egui::ScrollArea::vertical()
                        .id_salt("mb_tracks_scroll")
                        .max_height(190.0)
                        .show(&mut cols[1], |ui| {
                            for pos in 0..local_len {
                                let local_id = app.dialogs.mb_local_track_ids[pos];
                                let local_name = app
                                    .track_index_by_id
                                    .get(&local_id)
                                    .map(|&idx| app.tracks[idx].file_name.as_str())
                                    .unwrap_or("?");
                                let mb_idx = pos + app.dialogs.mb_track_offset;
                                let mb_label = detail
                                    .tracks
                                    .get(mb_idx)
                                    .map(|tr| format!("{}.{:02} {}", tr.disc, tr.position, tr.title))
                                    .unwrap_or_else(|| s.lbl_mb_unmatched_track.to_string());

                                ui.horizontal(|ui| {
                                    if small_icon_button(ui, IconKind::ArrowUp, pos > 0).clicked() {
                                        swap_pair = Some((pos, pos - 1));
                                    }
                                    if small_icon_button(
                                        ui,
                                        IconKind::ArrowDown,
                                        pos + 1 < local_len,
                                    )
                                    .clicked()
                                    {
                                        swap_pair = Some((pos, pos + 1));
                                    }
                                    ui.label(format!("{local_name}  ->  {mb_label}"));
                                });
                            }
                        });

                    if let Some((a, b)) = swap_pair {
                        app.dialogs.mb_local_track_ids.swap(a, b);
                    }
                } else {
                    cols[1].label(s.lbl_mb_select_release);
                }
            });

            ui.separator();
            let target_count = app.dialogs.mb_local_track_ids.len();
            let can_apply = app.dialogs.mb_selected_detail.is_some() && target_count > 0;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        can_apply,
                        egui::Button::new(format!("{} ({target_count})", s.btn_apply)),
                    )
                    .clicked()
                {
                    should_apply_release = true;
                }
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if should_apply_release {
        if let Some(detail) = app.dialogs.mb_selected_detail.clone() {
            let target_ids = app.dialogs.mb_local_track_ids.clone();
            let before = app.capture_snapshots(&target_ids);
            let offset = app.dialogs.mb_track_offset;
            let apply_cover = app.dialogs.mb_apply_cover;
            let cover_opt = app.dialogs.mb_cover.clone();
            let mut updated = 0usize;

            for (pos, track_id) in target_ids.into_iter().enumerate() {
                if let Some(&idx) = app.track_index_by_id.get(&track_id) {
                    let tr = &mut app.tracks[idx];
                    tr.current_tags.album = detail.title.clone();
                    tr.current_tags.album_artist = detail.artist.clone();
                    if !detail.year.is_empty() {
                        tr.current_tags.year = detail.year.clone();
                    }
                    tr.current_tags.disc_total = detail.disc_total.to_string();

                    if let Some(mb_tr) = detail.tracks.get(pos + offset) {
                        tr.current_tags.title = mb_tr.title.clone();
                        tr.current_tags.artist = mb_tr.artist.clone();
                        tr.current_tags.track = format!("{:02}", mb_tr.position);
                        tr.current_tags.track_total = format!("{:02}", mb_tr.total_in_disc);
                        tr.current_tags.disc = mb_tr.disc.to_string();
                    }
                    if apply_cover && let Some(art) = &cover_opt {
                        tr.cover_edit = CoverEdit::Modified(Some(art.clone()));
                    }
                    updated += 1;
                }
            }
            app.push_tag_history(s.hist_musicbrainz, before, None);
            app.cover_texture = None;
            app.editor_sync_needed = true;
            app.view_dirty = true;
            app.sort_needed = true;
            app.status_message =
                format!("Applied MusicBrainz metadata to {updated} track(s) (Ctrl+S to save).");
        }
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
