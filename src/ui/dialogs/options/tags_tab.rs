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
            ui.checkbox(&mut app.settings.io.tag_config.read.id3v2, "");
            ui.checkbox(&mut app.settings.io.tag_config.read.ape, "");
            ui.checkbox(&mut app.settings.io.tag_config.read.id3v1, "");
            ui.end_row();

            ui.label("Write");
            ui.checkbox(&mut app.settings.io.tag_config.write.id3v2, "");
            ui.checkbox(&mut app.settings.io.tag_config.write.ape, "");
            ui.checkbox(&mut app.settings.io.tag_config.write.id3v1, "");
            ui.end_row();

            ui.label("Remove on save");
            ui.checkbox(&mut app.settings.io.tag_config.remove.id3v2, "");
            ui.checkbox(&mut app.settings.io.tag_config.remove.ape, "");
            ui.checkbox(&mut app.settings.io.tag_config.remove.id3v1, "");
            ui.end_row();
        });

    ui.add_space(10.0);
    ui.strong("ID3v2 Version & Text Encoding");
    for enc in [
        Id3v2Encoding::V24Utf8,
        Id3v2Encoding::V23Utf16,
        Id3v2Encoding::V23Iso8859_1,
    ] {
        ui.radio_value(
            &mut app.settings.io.tag_config.id3v2_encoding,
            enc,
            enc.label(),
        );
    }
    ui.horizontal(|ui| {
        ui.label("Default ID3v2 language (COMM/USLT/SYLT):");
        ui.add(
            egui::TextEdit::singleline(&mut app.settings.io.tag_config.default_id3v2_lang)
                .desired_width(60.0)
                .hint_text("eng"),
        );
    });

    ui.add_space(10.0);
    ui.separator();
    ui.checkbox(
        &mut app.settings.io.preserve_mtime,
        "Preserve file modification time (mtime) when saving tags",
    );
    ui.checkbox(
        &mut app.settings.io.auto_save_on_selection_change,
        "Save Tag Panel changes automatically on selection change (without asking)",
    );
    ui.checkbox(
        &mut app.settings.io.scan_subdirectories,
        "Scan subdirectories when opening folders",
    );
    ui.checkbox(
        &mut app.settings.io.reload_last_folder_on_startup,
        "Reload last opened folder on startup",
    );
    ui.checkbox(
        &mut app.settings.io.list_chapters_as_files,
        "List chapters as separate files (MP4 / Matroska)",
    );
    ui.add_space(6.0);
    ui.strong("Filename & Rename Tools");
    ui.checkbox(
        &mut app.settings.patterns.pad_track_in_pattern,
        "Zero-pad track numbers (01) in Tag -> Filename",
    );
    ui.checkbox(
        &mut app.settings.io.prune_empty_dirs_on_move,
        "Remove empty parent folders after moving/renaming files",
    );
    ui.checkbox(
        &mut app.settings.io.move_companion_files_on_rename,
        "Move companion files (.jpg, .cue, .log, ...) when moving/renaming",
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.strong("Filename Illegal Character Replacements:");
        if ui.small_button("Reset").clicked() {
            app.settings.io.filename_char_replacements =
                crate::core::settings::default_filename_char_replacements();
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (src, repl) in &mut app.settings.io.filename_char_replacements {
            ui.label(egui::RichText::new(src.as_str()).monospace());
            ui.add(egui::TextEdit::singleline(repl).desired_width(28.0));
        }
    });
}

