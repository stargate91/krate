use eframe::egui;

use crate::core::settings::Id3v2Encoding;
use crate::ui::KrateApp;

pub(super) fn show_tags_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    ui.strong("Tag Formats (Read / Write / Remove)");
    ui.add_space(4.0);

    egui::Grid::new("tag_matrix_grid")
        .striped(true)
        .num_columns(4)
        .show(ui, |ui| {
            ui.label("");
            ui.strong("ID3v2");
            ui.strong("APEv2");
            ui.strong("ID3v1");
            ui.end_row();

            ui.label("Read");
            ui.checkbox(&mut app.settings.tag_config.read.id3v2, "");
            ui.checkbox(&mut app.settings.tag_config.read.ape, "");
            ui.checkbox(&mut app.settings.tag_config.read.id3v1, "");
            ui.end_row();

            ui.label("Write");
            if ui
                .checkbox(&mut app.settings.tag_config.write.id3v2, "")
                .changed()
            {
                app.settings.sync_legacy_tag_flags_from_config();
            }
            if ui
                .checkbox(&mut app.settings.tag_config.write.ape, "")
                .changed()
            {
                app.settings.sync_legacy_tag_flags_from_config();
            }
            if ui
                .checkbox(&mut app.settings.tag_config.write.id3v1, "")
                .changed()
            {
                app.settings.sync_legacy_tag_flags_from_config();
            }
            ui.end_row();

            ui.label("Remove on save");
            if ui
                .checkbox(&mut app.settings.tag_config.remove.id3v2, "")
                .changed()
            {
                app.settings.sync_legacy_tag_flags_from_config();
            }
            if ui
                .checkbox(&mut app.settings.tag_config.remove.ape, "")
                .changed()
            {
                app.settings.sync_legacy_tag_flags_from_config();
            }
            if ui
                .checkbox(&mut app.settings.tag_config.remove.id3v1, "")
                .changed()
            {
                app.settings.sync_legacy_tag_flags_from_config();
            }
            ui.end_row();
        });

    ui.add_space(10.0);
    ui.strong("ID3v2 Version & Text Encoding");
    for enc in [
        Id3v2Encoding::V24Utf8,
        Id3v2Encoding::V23Utf16,
        Id3v2Encoding::V23Iso8859_1,
    ] {
        if ui
            .radio_value(
                &mut app.settings.tag_config.id3v2_encoding,
                enc,
                enc.label(),
            )
            .changed()
        {
            app.settings.sync_legacy_tag_flags_from_config();
        }
    }
    ui.horizontal(|ui| {
        ui.label("Default ID3v2 language (COMM/USLT/SYLT):");
        ui.add(
            egui::TextEdit::singleline(&mut app.settings.tag_config.default_id3v2_lang)
                .desired_width(60.0)
                .hint_text("eng"),
        );
    });

    ui.add_space(10.0);
    ui.separator();
    ui.checkbox(
        &mut app.settings.preserve_mtime,
        "Preserve file modification time (mtime) when saving tags",
    );
    ui.checkbox(
        &mut app.settings.auto_save_on_batch,
        "Auto-save tags immediately after edits, actions, and converters",
    );
    ui.checkbox(
        &mut app.settings.auto_save_on_selection_change,
        "Auto-save modified tracks when changing file selection",
    );
    ui.checkbox(
        &mut app.settings.scan_subdirectories,
        "Scan subdirectories when opening folders",
    );
    ui.checkbox(
        &mut app.settings.reload_last_folder_on_startup,
        "Reload last opened folder on startup",
    );
    ui.checkbox(
        &mut app.settings.list_chapters_as_files,
        "List chapters as separate files (MP4 / Matroska)",
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.strong("Filename Illegal Character Replacements:");
        if ui.small_button("Reset").clicked() {
            app.settings.filename_char_replacements =
                crate::core::settings::default_filename_char_replacements();
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (src, repl) in &mut app.settings.filename_char_replacements {
            ui.label(egui::RichText::new(src.as_str()).monospace());
            ui.add(egui::TextEdit::singleline(repl).desired_width(28.0));
        }
    });
}

