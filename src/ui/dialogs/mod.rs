mod batch;
mod columns;
mod covers;
mod export;
mod extended;
mod numbering;
mod online_search;
mod options;
mod patterns;

pub use batch::{BatchDialogState, BatchTab};
pub use columns::ColumnsDialogState;
pub use covers::ManageCoversDialogState;
pub use export::ExportDialogState;
pub use extended::ExtendedTagsDialogState;
pub use online_search::OnlineSearchDialogState;
pub use options::OptionsDialogState;

use eframe::egui;

use crate::ui::{ActiveDialog, KrateApp};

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

pub fn show_dialogs(app: &mut KrateApp, ctx: &egui::Context) {
    match app.dialogs.active {
        ActiveDialog::None => {}
        ActiveDialog::TagToFilename => patterns::show_tag_to_filename(app, ctx),
        ActiveDialog::FilenameToTag => patterns::show_filename_to_tag(app, ctx),
        ActiveDialog::FilenameToFilename => patterns::show_filename_to_filename(app, ctx),
        ActiveDialog::TextToTag => patterns::show_text_to_tag(app, ctx),
        ActiveDialog::TagToTag => patterns::show_tag_to_tag(app, ctx),
        ActiveDialog::TrackNumbering => numbering::show_track_numbering(app, ctx),
        ActiveDialog::QuickAction => batch::show_quick_action(app, ctx),
        ActiveDialog::BatchActions => batch::show_batch_actions(app, ctx),
        ActiveDialog::ExtendedTags => extended::show_extended_tags(app, ctx),
        ActiveDialog::Export => export::show_export_dialog(app, ctx),
        ActiveDialog::MusicBrainz => online_search::show_online_search_dialog(app, ctx),
        ActiveDialog::Columns => columns::show_columns_dialog(app, ctx),
        ActiveDialog::Options => options::show_options_dialog(app, ctx),
        ActiveDialog::ScanErrors => columns::show_scan_errors_dialog(app, ctx),
        ActiveDialog::ManageCovers => covers::show_manage_covers_dialog(app, ctx),
        ActiveDialog::ConfirmClose => show_confirm_close_dialog(app, ctx),
        ActiveDialog::ConfirmDelete => show_confirm_delete_dialog(app, ctx),
        ActiveDialog::ConfirmStripTags => show_confirm_strip_dialog(app, ctx),
    }
}

fn show_confirm_strip_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let count = app.pending_strip_ids.len();
    let mut open = true;
    let mut confirmed = false;

    egui::Window::new("Confirm Strip All Tags")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!(
                "Remove ALL metadata tags and covers from {count} file(s) immediately on disk?"
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .button(
                        egui::RichText::new("Strip Tags")
                            .color(egui::Color32::from_rgb(235, 90, 90)),
                    )
                    .clicked()
                {
                    confirmed = true;
                }
                if ui.button(s.btn_cancel).clicked() {
                    app.pending_strip_ids.clear();
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if confirmed {
        app.confirm_strip_all_tags();
    } else if !open {
        app.pending_strip_ids.clear();
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_confirm_delete_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let count = app.pending_delete_ids.len();
    let mut open = true;
    let mut confirmed = false;

    egui::Window::new(s.dlg_confirm_delete_title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!("{count} file(s): {}", s.dlg_confirm_delete_body));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .button(
                        egui::RichText::new(s.dlg_delete_confirm_btn)
                            .color(egui::Color32::from_rgb(235, 90, 90)),
                    )
                    .clicked()
                {
                    confirmed = true;
                }
                if ui.button(s.btn_cancel).clicked() {
                    app.pending_delete_ids.clear();
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if confirmed {
        app.confirm_delete_tracks();
    } else if !open {
        app.pending_delete_ids.clear();
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_confirm_close_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let dirty = app.dirty_count();
    let mut open = true;
    let mut save_and_close = false;
    let mut discard_and_close = false;

    egui::Window::new(s.dlg_confirm_close_title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(format!("{dirty} {}", s.dlg_confirm_close_body_suffix));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(s.dlg_save_and_quit).clicked() {
                    save_and_close = true;
                }
                if ui.button(s.dlg_discard_and_quit).clicked() {
                    discard_and_close = true;
                }
                if ui.button(s.btn_cancel).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if save_and_close {
        app.pending_close_after_save = true;
        app.save_dirty_tracks(false);
        app.dialogs.active = ActiveDialog::None;
    } else if discard_and_close {
        app.allow_close = true;
        app.dialogs.active = ActiveDialog::None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
