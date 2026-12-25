use eframe::egui;

use crate::core::i18n::Locale;
use crate::core::settings::{
    AppSettings, ExternalToolDef, FieldMappingRule, FieldSize, Id3v2Encoding, TagFamily,
    TagInputKind, default_library_db_path, default_tag_panel_fields, detect_portable_dir,
    register_windows_explorer_menu,
};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, KrateApp};
use crate::worker::WorkerCommand;

pub fn show_options_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;

    egui::Window::new("Options")
        .open(&mut open)
        .default_width(640.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.dialogs.options_tab, 0, "Tags (MPEG / Encoding)");
                ui.selectable_value(&mut app.dialogs.options_tab, 1, "Field Mappings");
                ui.selectable_value(&mut app.dialogs.options_tab, 2, "Tag Panel");
                ui.selectable_value(&mut app.dialogs.options_tab, 3, "Genres");
                ui.selectable_value(&mut app.dialogs.options_tab, 4, "Tools / Backup");
                if ui.selectable_value(&mut app.dialogs.options_tab, 5, "Library").clicked() {
                    app.worker.send(WorkerCommand::LibraryRefreshStats {
                        db_path: default_library_db_path(),
                    });
                }
            });
            ui.separator();

            if app.dialogs.options_tab == 0 {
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
            } else if app.dialogs.options_tab == 1 {
                ui.label(
                    egui::RichText::new(
                        "Map format-specific raw fields/frames to canonical field names (e.g. ID3v2 TPE2 -> ALBUMARTIST, Vorbis DATE -> YEAR).",
                    )
                    .small()
                    .color(ui.visuals().weak_text_color()),
                );
                ui.add_space(6.0);

                let mut remove_idx: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .id_salt("field_mappings_scroll")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        egui::Grid::new("field_mappings_grid")
                            .striped(true)
                            .num_columns(4)
                            .show(ui, |ui| {
                                ui.strong("Tag Format");
                                ui.strong("Source Field");
                                ui.strong("Target Field");
                                ui.label("");
                                ui.end_row();

                                for (idx, rule) in app.settings.field_mappings.iter().enumerate() {
                                    ui.label(rule.tag_family.label());
                                    ui.label(egui::RichText::new(&rule.source_field).monospace());
                                    ui.label(egui::RichText::new(&rule.target_field).monospace());
                                    if small_icon_button(ui, IconKind::Clear, true).clicked() {
                                        remove_idx = Some(idx);
                                    }
                                    ui.end_row();
                                }
                            });
                    });

                if let Some(idx) = remove_idx {
                    app.settings.field_mappings.remove(idx);
                }

                ui.separator();
                ui.strong("Add Mapping Rule:");
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("mapping_family_combo")
                        .width(110.0)
                        .selected_text(app.dialogs.mapping_family.label())
                        .show_ui(ui, |ui| {
                            for fam in TagFamily::ALL {
                                ui.selectable_value(
                                    &mut app.dialogs.mapping_family,
                                    fam,
                                    fam.label(),
                                );
                            }
                        });
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.mapping_source)
                            .desired_width(150.0)
                            .hint_text("Source (e.g. TPE2)"),
                    );
                    ui.label("->");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.mapping_target)
                            .desired_width(150.0)
                            .hint_text("Target (e.g. ALBUMARTIST)"),
                    );
                    let can_add = !app.dialogs.mapping_source.trim().is_empty()
                        && !app.dialogs.mapping_target.trim().is_empty();
                    if ui.add_enabled(can_add, egui::Button::new("Add")).clicked() {
                        app.settings.field_mappings.push(FieldMappingRule {
                            tag_family: app.dialogs.mapping_family,
                            source_field: app.dialogs.mapping_source.trim().to_string(),
                            target_field: app
                                .dialogs
                                .mapping_target
                                .trim()
                                .to_ascii_uppercase(),
                        });
                        app.dialogs.mapping_source.clear();
                        app.dialogs.mapping_target.clear();
                    }
                });
            } else if app.dialogs.options_tab == 2 {
                ui.label(
                    egui::RichText::new("Customize which fields appear in the left Tag Panel, their order, and input style.")
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
                ui.add_space(6.0);

                let len = app.settings.tag_panel_fields.len();
                let mut swap_action: Option<(usize, usize)> = None;
                let mut remove_idx: Option<usize> = None;

                egui::ScrollArea::vertical()
                    .id_salt("tag_panel_fields_scroll")
                    .max_height(240.0)
                    .show(ui, |ui| {
                        for idx in 0..len {
                            let f = &mut app.settings.tag_panel_fields[idx];
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut f.visible, "");
                                ui.add(egui::TextEdit::singleline(&mut f.label).desired_width(110.0));
                                ui.add(egui::TextEdit::singleline(&mut f.field_name).desired_width(110.0));
                                egui::ComboBox::from_id_salt(("tp_kind", idx))
                                    .width(85.0)
                                    .selected_text(match f.kind {
                                        TagInputKind::Text => "Text",
                                        TagInputKind::Multiline => "Multiline",
                                        TagInputKind::Checkbox => "Checkbox",
                                        TagInputKind::GenreCombo => "Genre",
                                        TagInputKind::Heading => "Heading",
                                        TagInputKind::ReadOnlyInfo => "Info",
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut f.kind, TagInputKind::Text, "Text");
                                        ui.selectable_value(&mut f.kind, TagInputKind::Multiline, "Multiline");
                                        ui.selectable_value(&mut f.kind, TagInputKind::Checkbox, "Checkbox");
                                        ui.selectable_value(&mut f.kind, TagInputKind::GenreCombo, "Genre");
                                        ui.selectable_value(&mut f.kind, TagInputKind::Heading, "Heading");
                                        ui.selectable_value(&mut f.kind, TagInputKind::ReadOnlyInfo, "Info (Read-only)");
                                    });
                                if f.kind == TagInputKind::Multiline {
                                    ui.add(egui::DragValue::new(&mut f.desired_rows).range(1..=12));
                                }
                                ui.add(
                                    egui::TextEdit::singleline(&mut f.default_value)
                                        .desired_width(85.0)
                                        .hint_text("<keep>"),
                                );
                                egui::ComboBox::from_id_salt(("tp_size", idx))
                                    .width(55.0)
                                    .selected_text(match f.size {
                                        FieldSize::Full => "Full",
                                        FieldSize::Half => "Half",
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut f.size, FieldSize::Full, "Full");
                                        ui.selectable_value(&mut f.size, FieldSize::Half, "Half");
                                    });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if small_icon_button(ui, IconKind::Clear, true).clicked() {
                                        remove_idx = Some(idx);
                                    }
                                    if small_icon_button(ui, IconKind::ArrowDown, idx + 1 < len).clicked() {
                                        swap_action = Some((idx, idx + 1));
                                    }
                                    if small_icon_button(ui, IconKind::ArrowUp, idx > 0).clicked() {
                                        swap_action = Some((idx, idx - 1));
                                    }
                                });
                            });
                        }
                    });

                if let Some((a, b)) = swap_action {
                    app.settings.tag_panel_fields.swap(a, b);
                    app.editor_sync_needed = true;
                }
                if let Some(idx) = remove_idx {
                    app.settings.tag_panel_fields.remove(idx);
                    app.editor_sync_needed = true;
                }

                ui.separator();
                ui.strong("Add Tag Panel Field:");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.tp_new_label)
                            .desired_width(110.0)
                            .hint_text("Label (e.g. BPM)"),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.tp_new_field)
                            .desired_width(95.0)
                            .hint_text("Field (e.g. BPM)"),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.tp_new_default)
                            .desired_width(75.0)
                            .hint_text("Default"),
                    );
                    egui::ComboBox::from_id_salt("tp_new_kind")
                        .width(85.0)
                        .selected_text(match app.dialogs.tp_new_kind {
                            TagInputKind::Text => "Text",
                            TagInputKind::Multiline => "Multiline",
                            TagInputKind::Checkbox => "Checkbox",
                            TagInputKind::GenreCombo => "Genre",
                            TagInputKind::Heading => "Heading",
                            TagInputKind::ReadOnlyInfo => "Info",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut app.dialogs.tp_new_kind, TagInputKind::Text, "Text");
                            ui.selectable_value(&mut app.dialogs.tp_new_kind, TagInputKind::Multiline, "Multiline");
                            ui.selectable_value(&mut app.dialogs.tp_new_kind, TagInputKind::Checkbox, "Checkbox");
                            ui.selectable_value(&mut app.dialogs.tp_new_kind, TagInputKind::GenreCombo, "Genre");
                            ui.selectable_value(&mut app.dialogs.tp_new_kind, TagInputKind::Heading, "Heading");
                            ui.selectable_value(&mut app.dialogs.tp_new_kind, TagInputKind::ReadOnlyInfo, "Info (Read-only)");
                        });
                    egui::ComboBox::from_id_salt("tp_new_size")
                        .width(55.0)
                        .selected_text(match app.dialogs.tp_new_size {
                            FieldSize::Full => "Full",
                            FieldSize::Half => "Half",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut app.dialogs.tp_new_size, FieldSize::Full, "Full");
                            ui.selectable_value(&mut app.dialogs.tp_new_size, FieldSize::Half, "Half");
                        });
                    let can_add = !app.dialogs.tp_new_label.trim().is_empty()
                        && !app.dialogs.tp_new_field.trim().is_empty();
                    if ui.add_enabled(can_add, egui::Button::new("Add")).clicked() {
                        app.settings.tag_panel_fields.push(crate::core::settings::TagPanelFieldDef {
                            label: app.dialogs.tp_new_label.trim().to_string(),
                            field_name: app.dialogs.tp_new_field.trim().to_ascii_uppercase(),
                            kind: app.dialogs.tp_new_kind,
                            size: app.dialogs.tp_new_size,
                            visible: true,
                            desired_rows: 2,
                            default_value: app.dialogs.tp_new_default.trim().to_string(),
                        });
                        app.dialogs.tp_new_label.clear();
                        app.dialogs.tp_new_field.clear();
                        app.dialogs.tp_new_default.clear();
                        app.editor_sync_needed = true;
                    }
                });
                ui.add_space(4.0);
                if ui.button("Reset Default Panel Fields").clicked() {
                    app.settings.tag_panel_fields = default_tag_panel_fields();
                    app.editor_sync_needed = true;
                }
            } else if app.dialogs.options_tab == 3 {
                ui.checkbox(
                    &mut app.settings.use_only_custom_genres,
                    "Show only user-defined genres (hide built-in genre presets)",
                );
                ui.add_space(6.0);
                let mut del_genre: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .id_salt("custom_genres_scroll")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for (idx, g) in app.settings.custom_genres.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(g);
                                if small_icon_button(ui, IconKind::Clear, true).clicked() {
                                    del_genre = Some(idx);
                                }
                            });
                        }
                    });
                if let Some(idx) = del_genre {
                    app.settings.custom_genres.remove(idx);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.genre_new_input)
                            .desired_width(220.0)
                            .hint_text("Add custom genre (e.g. Post-Rock)"),
                    );
                    let trimmed = app.dialogs.genre_new_input.trim().to_string();
                    if ui.add_enabled(!trimmed.is_empty(), egui::Button::new("Add")).clicked() {
                        if !app
                            .settings
                            .custom_genres
                            .iter()
                            .any(|g| g.eq_ignore_ascii_case(&trimmed))
                        {
                            app.settings.custom_genres.push(trimmed);
                        }
                        app.dialogs.genre_new_input.clear();
                    }
                });
            } else if app.dialogs.options_tab == 4 {
                ui.strong("External Tools (Ctrl+1 .. Ctrl+0):");
                let mut del_tool: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .id_salt("ext_tools_scroll")
                    .max_height(150.0)
                    .show(ui, |ui| {
                        for (idx, tool) in app.settings.external_tools.iter().enumerate() {
                            let shortcut = if idx < 9 {
                                format!("Ctrl+{}", idx + 1)
                            } else if idx == 9 {
                                "Ctrl+0".to_string()
                            } else {
                                "-".to_string()
                            };
                            ui.horizontal(|ui| {
                                ui.label(format!("[{shortcut}] {}", tool.name));
                                ui.label(
                                    egui::RichText::new(format!("{} {}", tool.executable, tool.args_template))
                                        .small()
                                        .color(ui.visuals().weak_text_color()),
                                );
                                if small_icon_button(ui, IconKind::Clear, true).clicked() {
                                    del_tool = Some(idx);
                                }
                            });
                        }
                    });
                if let Some(idx) = del_tool {
                    app.settings.external_tools.remove(idx);
                }

                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.tool_new_name)
                            .desired_width(110.0)
                            .hint_text("Name (e.g. Audacity)"),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.tool_new_exe)
                            .desired_width(160.0)
                            .hint_text("Executable path"),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.dialogs.tool_new_args)
                            .desired_width(130.0)
                            .hint_text("Args (\"%_path%\")"),
                    );
                    ui.checkbox(&mut app.dialogs.tool_new_all, "All selected");
                    let can_add = !app.dialogs.tool_new_name.trim().is_empty()
                        && !app.dialogs.tool_new_exe.trim().is_empty();
                    if ui.add_enabled(can_add, egui::Button::new("Add")).clicked() {
                        app.settings.external_tools.push(ExternalToolDef {
                            name: app.dialogs.tool_new_name.trim().to_string(),
                            executable: app.dialogs.tool_new_exe.trim().to_string(),
                            args_template: app.dialogs.tool_new_args.trim().to_string(),
                            for_all_selected: app.dialogs.tool_new_all,
                        });
                        app.dialogs.tool_new_name.clear();
                        app.dialogs.tool_new_exe.clear();
                    }
                });

                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.strong("Interface Language:");
                    egui::ComboBox::from_id_salt("locale_combo")
                        .selected_text(app.settings.locale.label())
                        .show_ui(ui, |ui| {
                            for loc in Locale::ALL {
                                ui.selectable_value(&mut app.settings.locale, loc, loc.label());
                            }
                        });
                });
                ui.horizontal(|ui| {
                    let portable_status = if let Some(p) = detect_portable_dir() {
                        format!("Portable Mode ACTIVE ({})", p.display())
                    } else {
                        "Standard Mode (create 'krate.portable' next to exe or pass --portable)".to_string()
                    };
                    ui.label(
                        egui::RichText::new(portable_status)
                            .small()
                            .color(ui.visuals().weak_text_color()),
                    );
                });
                #[cfg(windows)]
                ui.horizontal(|ui| {
                    ui.strong("Windows Explorer:");
                    if ui.button("Register Context Menu").clicked() {
                        match register_windows_explorer_menu(true) {
                            Ok(()) => app.status_message = "Explorer context menu registered.".to_string(),
                            Err(e) => app.status_message = e,
                        }
                    }
                    if ui.button("Unregister").clicked() {
                        match register_windows_explorer_menu(false) {
                            Ok(()) => app.status_message = "Explorer context menu removed.".to_string(),
                            Err(e) => app.status_message = e,
                        }
                    }
                });
                ui.add_space(6.0);
                ui.strong("Configuration Backup & Portable Profile:");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Export Settings (.json)...").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_file_name("krate_settings.json")
                            .add_filter("JSON", &["json"])
                            .save_file()
                    {
                        match app.settings.export_settings_json() {
                            Ok(json) => {
                                let _ = std::fs::write(path, json);
                                app.status_message = "Settings exported.".to_string();
                            }
                            Err(e) => app.status_message = e,
                        }
                    }
                    if ui.button("Import Settings (.json)...").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("JSON", &["json"])
                            .pick_file()
                        && let Ok(text) = std::fs::read_to_string(path)
                    {
                        match AppSettings::import_settings_json(&text) {
                            Ok(imported) => {
                                app.settings = imported;
                                app.editor_sync_needed = true;
                                app.view_dirty = true;
                                app.status_message = "Settings imported.".to_string();
                            }
                            Err(e) => app.status_message = e,
                        }
                    }
                    if ui.button("Export Full Config (.zip)...").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .set_file_name("krate_config_backup.zip")
                            .add_filter("ZIP Archive", &["zip"])
                            .save_file()
                    {
                        match app.settings.export_full_config_zip(&path) {
                            Ok(cnt) => {
                                app.status_message =
                                    format!("Exported full config backup ({cnt} files).");
                            }
                            Err(e) => app.status_message = e,
                        }
                    }
                    if ui.button("Import Full Config (.zip)...").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("ZIP Archive", &["zip"])
                            .pick_file()
                    {
                        match AppSettings::import_full_config_zip(&path) {
                            Ok((imported, cnt)) => {
                                app.settings = imported;
                                app.dialogs.export_templates =
                                    crate::core::export::load_export_templates(None);
                                app.dialogs.web_sources =
                                    crate::core::websources::load_web_sources(None);
                                app.dialogs.src_scripts = crate::core::src_script::load_src_scripts(
                                    &crate::core::websources::default_websources_dir(),
                                );
                                app.editor_sync_needed = true;
                                app.view_dirty = true;
                                app.status_message =
                                    format!("Restored full config backup ({cnt} files).");
                            }
                            Err(e) => app.status_message = e,
                        }
                    }
                });
            } else if app.dialogs.options_tab == 5 {
                let db_path = default_library_db_path();
                ui.checkbox(
                    &mut app.settings.library_enabled,
                    "Enable SQLite Library Database Cache (faster loading & lower RAM on large collections)",
                );
                ui.label(
                    egui::RichText::new(format!("Database file: {}", db_path.display()))
                        .small()
                        .color(ui.visuals().weak_text_color()),
                );
                if let Some(st) = &app.dialogs.library_stats {
                    let size_kb = st.db_size_bytes as f64 / 1024.0;
                    ui.label(format!(
                        "Cached files: {}   |   Deduplicated covers: {}   |   Size: {:.1} KB",
                        st.file_count, st.cover_count, size_kb
                    ));
                }
                ui.add_space(6.0);
                ui.strong("Include Directories (leave empty to cache all scanned folders):");
                let mut rm_dir: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .id_salt("lib_include_dirs_scroll")
                    .max_height(140.0)
                    .show(ui, |ui| {
                        for (idx, d) in app.settings.library_include_dirs.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(d.display().to_string());
                                if small_icon_button(ui, IconKind::Clear, true)
                                    .on_hover_text("Remove folder")
                                    .clicked()
                                {
                                    rm_dir = Some(idx);
                                }
                            });
                        }
                    });
                if let Some(idx) = rm_dir {
                    app.settings.library_include_dirs.remove(idx);
                }
                ui.horizontal(|ui| {
                    if ui.button("+ Add Folder...").clicked()
                        && let Some(dir) = rfd::FileDialog::new().pick_folder()
                        && !app.settings.library_include_dirs.contains(&dir)
                    {
                        app.settings.library_include_dirs.push(dir);
                    }
                    if ui.button("Cleanup (Remove Missing)").clicked() {
                        app.worker.send(WorkerCommand::LibraryCleanup {
                            db_path: db_path.clone(),
                        });
                    }
                    if ui.button("Clear Cache").clicked() {
                        app.worker.send(WorkerCommand::LibraryClear {
                            db_path: db_path.clone(),
                        });
                    }
                    if ui.button("Refresh Stats").clicked() {
                        app.worker.send(WorkerCommand::LibraryRefreshStats { db_path });
                    }
                });
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(s.btn_close).clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

