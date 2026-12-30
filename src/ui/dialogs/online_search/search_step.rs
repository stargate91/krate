use eframe::egui;

use crate::core::discogs::DiscogsSearchMode;
use crate::core::i18n::Strings;
use crate::core::online_types::OnlineProvider;
use crate::ui::dialogs::dialog_footer;
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

pub(super) fn dispatch_search(app: &mut KrateApp) {
    let sample_path = app
        .dialogs
        .online
        .local_track_ids
        .iter()
        .flatten()
        .next()
        .and_then(|id| app.ws.track_by_id(*id).map(|tr| tr.path.clone()));
    let track_durations_secs: Vec<u64> = app
        .dialogs
        .online
        .local_track_ids
        .iter()
        .flatten()
        .filter_map(|id| {
            app.ws
                .track_by_id(*id)
                .map(|tr| tr.properties.duration_secs)
        })
        .collect();
    app.dialogs.online.reset_for_new_search();
    app.worker.send(WorkerCommand::SearchOnline {
        provider: app.dialogs.online.provider.clone(),
        artist: app.dialogs.online.artist_query.clone(),
        album: app.dialogs.online.album_query.clone(),
        discogs_mode: app.dialogs.online.discogs_mode,
        itunes_opts: app.dialogs.online.itunes_opts.clone(),
        bandcamp_opts: app.dialogs.online.bandcamp_opts.clone(),
        sample_path,
        track_durations_secs,
        web_sources: app.definitions.web_sources.clone(),
        cache_db_path: app
            .settings
            .io
            .library_enabled
            .then(crate::core::platform::default_library_db_path),
    });
}

pub(super) fn render_step_search_by(app: &mut KrateApp, s: &Strings, ui: &mut egui::Ui) {
    let mut start_search = false;
    let label_w = 88.0;

    if !matches!(
        app.dialogs.online.provider,
        OnlineProvider::AcoustId | OnlineProvider::GnuDb
    ) {
        let hide_artist = app.dialogs.online.provider == OnlineProvider::Discogs
            && app.dialogs.online.discogs_mode == DiscogsSearchMode::ReleaseId;
        if !hide_artist {
            ui.horizontal(|ui| {
                ui.add_sized([label_w, 20.0], egui::Label::new(s.lbl_artist));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.online.artist_query)
                        .desired_width(f32::INFINITY)
                        .hint_text("artist name"),
                );
                if r.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                    start_search = true;
                }
            });
            ui.add_space(4.0);
        }
        let (sec_lbl, sec_hint) = match &app.dialogs.online.provider {
            OnlineProvider::Discogs => (
                app.dialogs.online.discogs_mode.secondary_label(),
                app.dialogs.online.discogs_mode.secondary_hint(),
            ),
            OnlineProvider::MusicBrainz => (s.lbl_album_barcode, s.hint_album_barcode),
            OnlineProvider::Bandcamp => ("Album / Track:", "album or track title"),
            _ => ("Album:", "album title"),
        };
        ui.horizontal(|ui| {
            ui.add_sized([label_w, 20.0], egui::Label::new(sec_lbl));
            let r2 = ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.online.album_query)
                    .desired_width(f32::INFINITY)
                    .hint_text(sec_hint),
            );
            if r2.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                start_search = true;
            }
        });
    } else if app.dialogs.online.provider == OnlineProvider::AcoustId {
        ui.horizontal(|ui| {
            ui.add_sized([label_w, 20.0], egui::Label::new("Audio file:"));
            let track_lbl = app
                .dialogs
                .online
                .local_track_ids
                .iter()
                .flatten()
                .next()
                .and_then(|id| app.ws.track_by_id(*id))
                .map(|t| t.file_name.as_str())
                .unwrap_or("(no track selected)");
            ui.add(egui::Label::new(track_lbl).truncate());
        });
    } else {
        ui.horizontal(|ui| {
            ui.add_sized([label_w, 20.0], egui::Label::new("Local tracks:"));
            let cnt = app.dialogs.online.local_track_ids.iter().flatten().count();
            ui.label(format!("{cnt} track(s) for CD TOC lookup"));
        });
    }

    if let Some(err) = &app.dialogs.online.error {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(err).color(rack_ui::theme_tokens(ui.ctx()).danger));
    }

    ui.add_space(6.0);
    ui.separator();
    dialog_footer(ui, |ui| {
        if ui.button(s.btn_cancel).clicked() {
            app.dialogs.active = ActiveDialog::None;
        }
        if ui
            .add_enabled(!app.dialogs.online.loading, egui::Button::new("Next >"))
            .clicked()
        {
            start_search = true;
        }
    });

    if start_search {
        dispatch_search(app);
    }
}

