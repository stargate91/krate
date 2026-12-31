use eframe::egui;

use crate::core::settings::Id3v2Encoding;
use crate::ui::KrateApp;

pub(super) fn show_tags_root_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Tags");
        ui.add_space(4.0);
        ui.checkbox(
            &mut app.settings.io.auto_save_on_selection_change,
            "Save tags when using arrow keys/single mouse click",
        );
    });
}

pub(super) fn show_tags_mpeg_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Read");
        ui.add_space(2.0);
        egui::Grid::new("opt_mpeg_read_grid")
            .num_columns(2)
            .min_col_width(110.0)
            .show(ui, |ui| {
                ui.checkbox(&mut app.settings.io.tag_config.read.id3v1, "ID3v1");
                ui.checkbox(&mut app.settings.io.tag_config.read.ape, "APE");
                ui.end_row();
                ui.checkbox(&mut app.settings.io.tag_config.read.id3v2, "ID3v2");
                ui.label("");
                ui.end_row();
            });
    });

    ui.add_space(8.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Write");
        ui.add_space(2.0);
        egui::Grid::new("opt_mpeg_write_grid")
            .num_columns(2)
            .min_col_width(110.0)
            .show(ui, |ui| {
                ui.checkbox(&mut app.settings.io.tag_config.write.id3v1, "ID3v1");
                ui.checkbox(&mut app.settings.io.tag_config.write.ape, "APEv2");
                ui.end_row();
                ui.checkbox(&mut app.settings.io.tag_config.write.id3v2, "ID3v2");
                ui.label("");
                ui.end_row();
            });
        ui.indent("id3v2_enc_indent", |ui| {
            ui.add_enabled_ui(app.settings.io.tag_config.write.id3v2, |ui| {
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
            });
        });
    });

    ui.add_space(8.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Remove");
        ui.add_space(2.0);
        egui::Grid::new("opt_mpeg_remove_grid")
            .num_columns(2)
            .min_col_width(110.0)
            .show(ui, |ui| {
                ui.checkbox(&mut app.settings.io.tag_config.remove.id3v1, "ID3v1");
                ui.checkbox(&mut app.settings.io.tag_config.remove.ape, "APE");
                ui.end_row();
                ui.checkbox(&mut app.settings.io.tag_config.remove.id3v2, "ID3v2");
                ui.label("");
                ui.end_row();
            });
    });
}

pub(super) fn show_tags_ape_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Read");
        ui.add_space(2.0);
        ui.checkbox(&mut app.settings.io.ape_tag_config.read.id3v1, "ID3v1");
        ui.checkbox(&mut app.settings.io.ape_tag_config.read.ape, "APE");
    });

    ui.add_space(8.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Write");
        ui.add_space(2.0);
        ui.checkbox(&mut app.settings.io.ape_tag_config.write.id3v1, "ID3v1");
        ui.checkbox(&mut app.settings.io.ape_tag_config.write.ape, "APEv2");
    });

    ui.add_space(8.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("Remove");
        ui.add_space(2.0);
        ui.checkbox(&mut app.settings.io.ape_tag_config.remove.id3v1, "ID3v1");
        ui.checkbox(&mut app.settings.io.ape_tag_config.remove.id3v2, "ID3v2");
        ui.checkbox(&mut app.settings.io.ape_tag_config.remove.ape, "APE");
    });
}

pub(super) fn show_tags_advanced_tab(app: &mut KrateApp, ui: &mut egui::Ui) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.strong("ID3v2 comment language code (ISO-639-2)");
        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::singleline(&mut app.settings.io.tag_config.default_id3v2_lang)
                .desired_width(140.0)
                .hint_text("eng"),
        );
    });
    ui.add_space(8.0);
    ui.checkbox(
        &mut app.settings.io.list_chapters_as_files,
        "List chapters as separate files",
    );
}
