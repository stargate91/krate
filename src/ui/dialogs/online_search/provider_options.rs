use eframe::egui;

use crate::core::bandcamp::BandcampDateFormat;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::i18n::Strings;
use crate::core::itunes::ITUNES_COUNTRIES;
use crate::core::online_types::{CoverResolution, OnlineProvider};
use crate::core::settings::AppSettings;
use crate::core::websources::default_websources_dir;
use crate::ui::definitions::ExternalDefinitions;

use super::OnlineSearchDialogState;

pub(super) fn render_provider_options(
    online: &mut OnlineSearchDialogState,
    settings: &mut AppSettings,
    definitions: &mut ExternalDefinitions,
    s: &Strings,
    ui: &mut egui::Ui,
) {
    match &online.provider {
        OnlineProvider::MusicBrainz => {
            ui.horizontal(|ui| {
                ui.label("Cover Art Archive size:");
                egui::ComboBox::from_id_salt("mb_cover_res_combo")
                    .width(95.0)
                    .selected_text(online.cover_resolution.label())
                    .show_ui(ui, |ui| {
                        for r in [
                            CoverResolution::Thumb250,
                            CoverResolution::Medium500,
                            CoverResolution::Large1200,
                            CoverResolution::Original,
                        ] {
                            ui.selectable_value(&mut online.cover_resolution, r, r.label());
                        }
                    });
                ui.checkbox(
                    &mut online.fetch_all_covers,
                    "Fetch all cover types (Front/Back/Media)",
                );
            });
        }
        OnlineProvider::Discogs => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Search mode:");
                egui::ComboBox::from_id_salt("discogs_mode_combo")
                    .width(120.0)
                    .selected_text(online.discogs_mode.label())
                    .show_ui(ui, |ui| {
                        for m in DiscogsSearchMode::ALL {
                            ui.selectable_value(&mut online.discogs_mode, m, m.label());
                        }
                    });
                ui.label(s.lbl_discogs_token);
                ui.add(
                    egui::TextEdit::singleline(&mut settings.discogs_token)
                        .password(true)
                        .desired_width(180.0),
                );
                ui.checkbox(
                    &mut settings.discogs_fetch_all_covers,
                    "Fetch multiple images (up to 5)",
                );
            });
        }
        OnlineProvider::AppleMusic | OnlineProvider::Itunes => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Country / Storefront:");
                let cur_cc = online.itunes_opts.country.to_ascii_lowercase();
                let cur_lbl = ITUNES_COUNTRIES
                    .iter()
                    .find(|(code, _)| *code == cur_cc)
                    .map(|(_, lbl)| *lbl)
                    .unwrap_or(cur_cc.as_str());
                egui::ComboBox::from_id_salt("itunes_country_combo")
                    .width(170.0)
                    .selected_text(cur_lbl)
                    .show_ui(ui, |ui| {
                        for &(code, lbl) in ITUNES_COUNTRIES {
                            ui.selectable_value(
                                &mut online.itunes_opts.country,
                                code.to_string(),
                                lbl,
                            );
                        }
                    });
                ui.add(egui::TextEdit::singleline(&mut online.itunes_opts.country).desired_width(40.0));
                ui.label("Cover size:");
                egui::ComboBox::from_id_salt("itunes_cover_sz_combo")
                    .width(100.0)
                    .selected_text(format!("{} px", online.itunes_opts.cover_size))
                    .show_ui(ui, |ui| {
                        for sz in [600u32, 1200, 3000] {
                            ui.selectable_value(
                                &mut online.itunes_opts.cover_size,
                                sz,
                                format!("{sz} px"),
                            );
                        }
                    });
            });
        }
        OnlineProvider::Bandcamp => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Year format:");
                egui::ComboBox::from_id_salt("bandcamp_date_fmt")
                    .width(110.0)
                    .selected_text(online.bandcamp_opts.date_format.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut online.bandcamp_opts.date_format,
                            BandcampDateFormat::YearOnly,
                            BandcampDateFormat::YearOnly.label(),
                        );
                        ui.selectable_value(
                            &mut online.bandcamp_opts.date_format,
                            BandcampDateFormat::FullDate,
                            BandcampDateFormat::FullDate.label(),
                        );
                    });
                ui.checkbox(
                    &mut online.bandcamp_opts.highest_quality_cover,
                    "Highest quality cover art (_0)",
                );
                ui.checkbox(
                    &mut online.bandcamp_opts.include_tracks,
                    "Results include albums / tracks",
                );
            });
        }
        OnlineProvider::Deezer => {
            ui.label(
                egui::RichText::new("Searches Deezer albums via api.deezer.com (includes UPC, ISRC, and 1000px cover art).")
                    .small()
                    .color(ui.visuals().weak_text_color()),
            );
        }
        OnlineProvider::AcoustId => {
            ui.horizontal(|ui| {
                ui.label("AcoustID API Key:");
                ui.add(
                    egui::TextEdit::singleline(&mut settings.acoustid_api_key)
                        .password(true)
                        .desired_width(220.0),
                );
                ui.label(
                    egui::RichText::new("Uses local 'fpcalc' CLI on the first track and matches against MusicBrainz.")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            });
        }
        OnlineProvider::WebSource(_) => {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Reload Web Sources").clicked() {
                    definitions.reload_web_sources();
                }
                if ui.small_button("Open Folder").clicked() {
                    let dir = default_websources_dir();
                    if let Err(e) = std::fs::create_dir_all(&dir) {
                        tracing::warn!(dir = %dir.display(), error = %e, "Failed creating websources directory");
                        online.error = Some(format!("Failed creating Web Sources folder: {e}"));
                    } else if let Err(e) = open::that(&dir) {
                        tracing::warn!(dir = %dir.display(), error = %e, "Failed opening websources directory");
                        online.error = Some(format!("Failed opening Web Sources folder: {e}"));
                    }
                }
                ui.label(
                    egui::RichText::new("Drop .json Web Source files in the folder.")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            });
        }
        OnlineProvider::GnuDb => {}
    }
}

