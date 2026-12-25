use eframe::egui;

use crate::core::bandcamp::BandcampDateFormat;
use crate::core::discogs::DiscogsSearchMode;
use crate::core::i18n::Strings;
use crate::core::itunes::ITUNES_COUNTRIES;
use crate::core::online_types::{CoverResolution, OnlineProvider};
use crate::core::settings::AppSettings;
use crate::core::src_script::{SrcScriptDef, load_src_scripts};
use crate::core::websources::{WebSourceDef, default_websources_dir, load_web_sources};

use super::OnlineSearchDialogState;

pub(super) fn render_provider_options(
    online: &mut OnlineSearchDialogState,
    settings: &mut AppSettings,
    web_sources: &mut Vec<WebSourceDef>,
    src_scripts: &mut Vec<SrcScriptDef>,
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
        OnlineProvider::WebSource(_) | OnlineProvider::SrcScript(_) => {
            ui.horizontal_wrapped(|ui| {
                if let OnlineProvider::SrcScript(ref sname) = online.provider
                    && let Some(def) = src_scripts.iter().find(|d| &d.name == sname)
                {
                    if !def.search_by.is_empty() {
                        if online.src_search_by_idx >= def.search_by.len() {
                            online.src_search_by_idx = 0;
                        }
                        let sel_lbl = def.search_by[online.src_search_by_idx].0.as_str();
                        ui.label("Search by:");
                        egui::ComboBox::from_id_salt("src_search_by_combo")
                            .width(130.0)
                            .selected_text(sel_lbl)
                            .show_ui(ui, |ui| {
                                for (idx, (lbl, _)) in def.search_by.iter().enumerate() {
                                    ui.selectable_value(&mut online.src_search_by_idx, idx, lbl);
                                }
                            });
                    }
                    if !def.settings_defs.is_empty() {
                        let defs = def.settings_defs.clone();
                        for (k, _lbl, default_val) in defs {
                            let entry = online
                                .src_settings
                                .entry(k.clone())
                                .or_insert_with(|| default_val.clone());
                            ui.label(format!("{k}:"));
                            ui.add(egui::TextEdit::singleline(entry).desired_width(90.0));
                        }
                    }
                }
                if ui.small_button("Reload Web Sources").clicked() {
                    *web_sources = load_web_sources(None);
                    *src_scripts = load_src_scripts(&default_websources_dir());
                }
                if ui.small_button("Open Folder").clicked() {
                    let dir = default_websources_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = open::that(&dir);
                }
                ui.label(
                    egui::RichText::new("Drop .json or Mp3tag .src Web Source files in the folder.")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
            });
        }
        _ => {}
    }
}

