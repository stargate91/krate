use eframe::egui;

use crate::core::bandcamp::BandcampDateFormat;
use crate::core::itunes::ITUNES_COUNTRIES;
use crate::core::online_types::CoverResolution;
use crate::core::websources::default_websources_dir;
use crate::ui::KrateApp;
use crate::ui::scrollbar::krate_scroll_vertical;

pub(super) fn show_tag_sources_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    let s = app.strings();

    krate_scroll_vertical(ui, "options_tag_sources_scroll", Some(320.0), |ui| {
        ui.strong("Discogs");
        ui.horizontal(|ui| {
            ui.label(s.lbl_discogs_token);
            ui.add(
                egui::TextEdit::singleline(&mut app.settings.discogs_token)
                    .password(true)
                    .hint_text("Optional (built-in Krate key active)")
                    .desired_width(260.0),
            );
        });
        ui.checkbox(
            &mut app.settings.discogs_fetch_all_covers,
            "Fetch multiple cover images by default (up to 5)",
        );

        ui.add_space(8.0);
        ui.separator();
        ui.strong("MusicBrainz / Cover Art Archive");
        ui.horizontal(|ui| {
            ui.label("Cover resolution:");
            egui::ComboBox::from_id_salt("opt_mb_cover_res")
                .width(120.0)
                .selected_text(app.dialogs.online.cover_resolution.label())
                .show_ui(ui, |ui| {
                    for r in [
                        CoverResolution::Thumb250,
                        CoverResolution::Medium500,
                        CoverResolution::Large1200,
                        CoverResolution::Original,
                    ] {
                        ui.selectable_value(&mut app.dialogs.online.cover_resolution, r, r.label());
                    }
                });
        });
        ui.checkbox(
            &mut app.dialogs.online.fetch_all_covers,
            "Fetch all Cover Art Archive types (Front / Back / Media)",
        );

        ui.add_space(8.0);
        ui.separator();
        ui.strong("AcoustID (Audio Fingerprint)");
        ui.horizontal(|ui| {
            ui.label("API Key:");
            ui.add(
                egui::TextEdit::singleline(&mut app.settings.acoustid_api_key)
                    .password(true)
                    .desired_width(260.0),
            );
        });

        ui.add_space(8.0);
        ui.separator();
        ui.strong("Apple Music / iTunes Store");
        ui.horizontal(|ui| {
            ui.label("Country / Storefront:");
            let cur_cc = app.dialogs.online.itunes_opts.country.to_ascii_lowercase();
            let cur_lbl = ITUNES_COUNTRIES
                .iter()
                .find(|(code, _)| *code == cur_cc)
                .map(|(_, lbl)| *lbl)
                .unwrap_or(cur_cc.as_str());
            egui::ComboBox::from_id_salt("opt_itunes_country")
                .width(175.0)
                .selected_text(cur_lbl)
                .show_ui(ui, |ui| {
                    for &(code, lbl) in ITUNES_COUNTRIES {
                        ui.selectable_value(
                            &mut app.dialogs.online.itunes_opts.country,
                            code.to_string(),
                            lbl,
                        );
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.online.itunes_opts.country)
                    .desired_width(40.0),
            );
            ui.label("Cover size:");
            egui::ComboBox::from_id_salt("opt_itunes_cover_sz")
                .width(95.0)
                .selected_text(format!("{} px", app.dialogs.online.itunes_opts.cover_size))
                .show_ui(ui, |ui| {
                    for sz in [600u32, 1200, 3000] {
                        ui.selectable_value(
                            &mut app.dialogs.online.itunes_opts.cover_size,
                            sz,
                            format!("{sz} px"),
                        );
                    }
                });
        });

        ui.add_space(8.0);
        ui.separator();
        ui.strong("Bandcamp");
        ui.horizontal(|ui| {
            ui.label("Year format:");
            egui::ComboBox::from_id_salt("opt_bandcamp_date_fmt")
                .width(110.0)
                .selected_text(app.dialogs.online.bandcamp_opts.date_format.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut app.dialogs.online.bandcamp_opts.date_format,
                        BandcampDateFormat::YearOnly,
                        BandcampDateFormat::YearOnly.label(),
                    );
                    ui.selectable_value(
                        &mut app.dialogs.online.bandcamp_opts.date_format,
                        BandcampDateFormat::FullDate,
                        BandcampDateFormat::FullDate.label(),
                    );
                });
        });
        ui.checkbox(
            &mut app.dialogs.online.bandcamp_opts.highest_quality_cover,
            "Download highest quality cover art (_0)",
        );
        ui.checkbox(
            &mut app.dialogs.online.bandcamp_opts.include_tracks,
            "Results include albums and individual tracks",
        );

        ui.add_space(8.0);
        ui.separator();
        ui.strong("User Web Sources");
        ui.horizontal(|ui| {
            if ui.button("Reload Web Sources").clicked() {
                app.definitions.reload_web_sources();
            }
            if ui.button("Open Web Sources Folder").clicked() {
                let dir = default_websources_dir();
                if let Err(e) = std::fs::create_dir_all(&dir) {
                    tracing::warn!(dir = %dir.display(), error = %e, "Failed creating websources directory");
                    app.status_message = format!("Failed creating Web Sources folder: {e}");
                } else if let Err(e) = open::that(&dir) {
                    tracing::warn!(dir = %dir.display(), error = %e, "Failed opening websources directory");
                    app.status_message = format!("Failed opening Web Sources folder: {e}");
                }
            }
        });
    });
}

