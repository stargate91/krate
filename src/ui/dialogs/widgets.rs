use eframe::egui;

pub fn common_extended_field_suggestions() -> &'static [&'static str] {
    &[
        "BPM",
        "ISRC",
        "BARCODE",
        "LABEL",
        "PUBLISHER",
        "CATALOGNUMBER",
        "MOOD",
        "INITIALKEY",
        "CONDUCTOR",
        "REMIXER",
        "PRODUCER",
        "LYRICIST",
        "DISCSUBTITLE",
        "COMPILATION",
        "COPYRIGHT",
        "LANGUAGE",
        "LYRICS",
        "RELEASECOUNTRY",
        "RELEASETYPE",
        "REPLAYGAIN_TRACK_GAIN",
        "REPLAYGAIN_ALBUM_GAIN",
        "MUSICBRAINZ_ALBUMID",
        "MUSICBRAINZ_ARTISTID",
        "MUSICBRAINZ_TRACKID",
    ]
}

pub fn format_string_field(
    ui: &mut egui::Ui,
    _id_salt: &str,
    value: &mut String,
    width: f32,
    pattern_history: &[String],
    favorite_patterns: &mut Vec<String>,
) {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(value).desired_width(width));
        ui.menu_button("▾", |ui| {
            ui.set_min_width(240.0);
            if !favorite_patterns.is_empty() {
                ui.menu_button("Favorites", |ui| {
                    let mut remove_idx: Option<usize> = None;
                    for (idx, fav) in favorite_patterns.clone().into_iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.button(&fav).clicked() {
                                *value = fav;
                                ui.close();
                            }
                            if ui.small_button("x").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                    }
                    if let Some(i) = remove_idx {
                        favorite_patterns.remove(i);
                    }
                });
            }
            if !value.trim().is_empty()
                && !favorite_patterns.iter().any(|f| f == value.trim())
                && ui.button("+ Save current to Favorites").clicked()
            {
                favorite_patterns.push(value.trim().to_string());
                ui.close();
            }
            if !pattern_history.is_empty() {
                ui.menu_button("Recent", |ui| {
                    for hist in pattern_history {
                        if ui.button(hist).clicked() {
                            *value = hist.clone();
                            ui.close();
                        }
                    }
                });
            }
            ui.separator();
            ui.menu_button("Tag Fields (%...%)", |ui| {
                for tok in [
                    "%title%",
                    "%artist%",
                    "%album%",
                    "%albumartist%",
                    "%composer%",
                    "%year%",
                    "%track%",
                    "%tracktotal%",
                    "%disc%",
                    "%disctotal%",
                    "%genre%",
                    "%comment%",
                    "%isrc%",
                    "%bpm%",
                    "%publisher%",
                    "%catalognumber%",
                ] {
                    if ui.button(tok).clicked() {
                        value.push_str(tok);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Info Placeholders (%_*%)", |ui| {
                for tok in [
                    "%_filename%",
                    "%_filename_ext%",
                    "%_extension%",
                    "%_directory%",
                    "%_parent_directory%",
                    "%_folderpath%",
                    "%_path%",
                    "%_length%",
                    "%_bitrate%",
                    "%_codec%",
                    "%_covers%",
                    "%_tag_read%",
                    "%_counter%",
                    "%_total_files%",
                    "%_md5%",
                ] {
                    if ui.button(tok).clicked() {
                        value.push_str(tok);
                        ui.close();
                    }
                }
            });
            ui.menu_button("Functions ($...)", |ui| {
                for snippet in [
                    "$num(%track%,2)",
                    "$if2(%albumartist%,%artist%)",
                    "$if(%year%,%year% - ,)",
                    "[%year% - ]",
                    "$caps(%title%)",
                    "$lower()",
                    "$upper()",
                    "$replace(,,)",
                    "$regexp(,,)",
                    "$cutLeft(,1)",
                    "$puts(k,v)$get(k)",
                    "$meta_sep(GENRE,; )",
                ] {
                    if ui.button(snippet).clicked() {
                        value.push_str(snippet);
                        ui.close();
                    }
                }
            });
        });
    });
}

/// Renders a right-aligned dialog footer row (`right_to_left` layout; add rightmost button first).
pub fn dialog_footer(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add_contents);
}

