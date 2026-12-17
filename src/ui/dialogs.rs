use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use eframe::egui;

use crate::core::actions::{
    ActionGroup, CaseMode, FieldTarget, apply_action_group, apply_batch_action,
    apply_track_numbering, default_action_groups, preview_batch_action, preview_track_numbering,
};
use crate::core::model::{CoverEdit, FieldKey};
use crate::core::pattern::{preview_filename_to_tag, preview_tag_to_filename};
use crate::ui::icons::{IconKind, small_icon_button};
use crate::ui::{ActiveDialog, BatchTab, KrateApp};
use crate::worker::WorkerCommand;

pub fn show_dialogs(app: &mut KrateApp, ctx: &egui::Context) {
    match app.dialogs.active {
        ActiveDialog::None => {}
        ActiveDialog::TagToFilename => show_tag_to_filename(app, ctx),
        ActiveDialog::FilenameToTag => show_filename_to_tag(app, ctx),
        ActiveDialog::TrackNumbering => show_track_numbering(app, ctx),
        ActiveDialog::BatchActions => show_batch_actions(app, ctx),
        ActiveDialog::MusicBrainz => show_musicbrainz_dialog(app, ctx),
        ActiveDialog::Columns => show_columns_dialog(app, ctx),
    }
}

fn show_tag_to_filename(app: &mut KrateApp, ctx: &egui::Context) {
    let mut open = true;
    let mut should_rename = false;

    egui::Window::new("Tag → Fájlnév")
        .open(&mut open)
        .default_width(700.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.label("Minta (használható tokenek: %track%, %artist%, %title%, %album%, %albumartist%, %year%, %disc%, %genre%):");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.settings.tag_to_filename_pattern)
                        .desired_width(360.0),
                );
                ui.checkbox(&mut app.settings.pad_track_in_pattern, "01 sorszám");
            });

            ui.horizontal_wrapped(|ui| {
                ui.label("Sablonok:");
                for preset in [
                    "%track% - %artist% - %title%",
                    "%track% - %title%",
                    "%artist% - %title%",
                    "%artist%/%album%/%track% - %title%",
                ] {
                    if ui.small_button(preset).clicked() {
                        app.settings.tag_to_filename_pattern = preset.to_string();
                    }
                }
            });

            ui.separator();
            let targets = app.target_tracks_for_tool();
            let previews = preview_tag_to_filename(
                &targets,
                &app.settings.tag_to_filename_pattern,
                app.settings.pad_track_in_pattern,
            );
            let changed_count = previews
                .iter()
                .filter(|p| p.changed && p.error.is_none())
                .count();
            let error_count = previews.iter().filter(|p| p.error.is_some()).count();

            ui.label(format!(
                "Élő előnézet ({} célfájl, {} átnevezendő, {} ütközés/hiba):",
                previews.len(),
                changed_count,
                error_count
            ));

            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                egui::Grid::new("t2f_preview_grid")
                    .striped(true)
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.strong("Régi fájlnév");
                        ui.strong("Új fájlnév");
                        ui.end_row();
                        for row in previews.iter().take(200) {
                            ui.label(&row.old_name);
                            if let Some(err) = &row.error {
                                ui.label(
                                    egui::RichText::new(format!("{} ({err})", row.new_name))
                                        .color(egui::Color32::from_rgb(225, 80, 80)),
                                );
                            } else if row.changed {
                                ui.label(
                                    egui::RichText::new(&row.new_name)
                                        .color(egui::Color32::from_rgb(100, 200, 130)),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(&row.new_name)
                                        .color(ui.visuals().weak_text_color()),
                                );
                            }
                            ui.end_row();
                        }
                    });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        changed_count > 0 && error_count == 0 && !app.worker_status.renaming,
                        egui::Button::new(format!("Átnevezés ({changed_count} fájl)")),
                    )
                    .clicked()
                {
                    should_rename = true;
                }
                if error_count > 0 {
                    ui.label(
                        egui::RichText::new("Javítsd az ütközéseket az átnevezés előtt.")
                            .small()
                            .color(egui::Color32::from_rgb(225, 80, 80)),
                    );
                }
                if ui.button("Bezárás").clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if should_rename {
        let targets = app.target_tracks_for_tool();
        let previews = preview_tag_to_filename(
            &targets,
            &app.settings.tag_to_filename_pattern,
            app.settings.pad_track_in_pattern,
        );
        let jobs: Vec<(u64, PathBuf, String)> = previews
            .into_iter()
            .filter(|p| p.changed && p.error.is_none())
            .filter_map(|p| {
                app.track_index_by_id
                    .get(&p.track_id)
                    .map(|&idx| (p.track_id, app.tracks[idx].path.clone(), p.new_name))
            })
            .collect();
        if !jobs.is_empty() {
            app.worker_status.renaming = true;
            app.status_message = format!("{} fájl átnevezése...", jobs.len());
            app.worker.send(WorkerCommand::RenameTracks { jobs });
        }
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_filename_to_tag(app: &mut KrateApp, ctx: &egui::Context) {
    let mut open = true;
    let mut should_apply = false;

    egui::Window::new("Fájlnév → Tag")
        .open(&mut open)
        .default_width(700.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.label("Minta (kiterjesztés nélkül illeszt a fájlnévre; %dummy% a figyelmen kívül hagyott részekhez):");
            ui.add(
                egui::TextEdit::singleline(&mut app.settings.filename_to_tag_pattern)
                    .desired_width(420.0),
            );

            ui.horizontal_wrapped(|ui| {
                ui.label("Sablonok:");
                for preset in [
                    "%track% - %artist% - %title%",
                    "%track% - %title%",
                    "%artist% - %title%",
                    "%track%. %title%",
                    "%artist% - %album% - %track% - %title%",
                ] {
                    if ui.small_button(preset).clicked() {
                        app.settings.filename_to_tag_pattern = preset.to_string();
                    }
                }
            });

            ui.separator();
            let targets = app.target_tracks_for_tool();
            match preview_filename_to_tag(&targets, &app.settings.filename_to_tag_pattern) {
                Ok(previews) => {
                    let matched_count = previews.iter().filter(|p| p.matched).count();
                    ui.label(format!(
                        "Élő előnézet ({matched_count}/{} fájl illeszkedik):",
                        previews.len()
                    ));

                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        egui::Grid::new("f2t_preview_grid")
                            .striped(true)
                            .num_columns(2)
                            .show(ui, |ui| {
                                ui.strong("Fájlnév");
                                ui.strong("Kinyert tagek");
                                ui.end_row();
                                for row in previews.iter().take(200) {
                                    ui.label(&row.file_name);
                                    if row.matched {
                                        let summary: Vec<String> = row
                                            .updates
                                            .iter()
                                            .map(|(k, _, new_v)| format!("{}: \"{}\"", k.label(), new_v))
                                            .collect();
                                        ui.label(
                                            egui::RichText::new(summary.join("  |  "))
                                                .color(egui::Color32::from_rgb(100, 200, 130)),
                                        );
                                    } else {
                                        ui.label(
                                            egui::RichText::new("Nem illeszkedik a mintára")
                                                .color(ui.visuals().weak_text_color()),
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                    });

                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                matched_count > 0,
                                egui::Button::new(format!("Tagek alkalmazása ({matched_count})")),
                            )
                            .clicked()
                        {
                            should_apply = true;
                        }
                        if ui.button("Bezárás").clicked() {
                            app.dialogs.active = ActiveDialog::None;
                        }
                    });
                }
                Err(err) => {
                    ui.label(
                        egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)),
                    );
                }
            }
        });

    if should_apply {
        let targets = app.target_tracks_for_tool();
        if let Ok(previews) =
            preview_filename_to_tag(&targets, &app.settings.filename_to_tag_pattern)
        {
            let matched_ids: Vec<u64> = previews
                .iter()
                .filter(|p| p.matched)
                .map(|p| p.track_id)
                .collect();
            let before = app.capture_snapshots(&matched_ids);
            let mut applied = 0usize;
            for p in previews {
                if !p.matched {
                    continue;
                }
                if let Some(&idx) = app.track_index_by_id.get(&p.track_id) {
                    for (k, _, new_v) in p.updates {
                        app.tracks[idx].current_tags.set(k, new_v);
                    }
                    applied += 1;
                }
            }
            app.push_history("Fájlnév → Tag", before, None);
            app.editor_sync_needed = true;
            app.view_dirty = true;
            app.sort_needed = true;
            app.status_message =
                format!("{applied} sáv tagjei frissítve a fájlnévből (Ctrl+S a mentéshez).");
        }
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_track_numbering(app: &mut KrateApp, ctx: &egui::Context) {
    let mut open = true;
    let mut should_apply = false;

    egui::Window::new("Automatikus sorszámozás (Track # varázsló)")
        .open(&mut open)
        .default_width(560.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Kezdő sorszám:");
                ui.add(egui::DragValue::new(&mut app.dialogs.numbering.start_at).range(1..=999));
                ui.separator();
                ui.label("Nullával feltöltés (számjegyek):");
                ui.add(egui::DragValue::new(&mut app.dialogs.numbering.zero_pad).range(1..=4));
            });

            ui.checkbox(
                &mut app.dialogs.numbering.save_total,
                "Összes sávszám mentése is (pl. 01/12)",
            );
            ui.checkbox(
                &mut app.dialogs.numbering.reset_per_folder,
                "Számláló újraindítása mappánként",
            );
            ui.checkbox(
                &mut app.dialogs.numbering.reset_per_disc,
                "Számláló újraindítása lemezenként (Disc #)",
            );

            ui.separator();
            let targets = app.target_tracks_for_tool();
            let previews = preview_track_numbering(&targets, &app.dialogs.numbering);
            ui.label(format!("Élő előnézet ({} sáv):", previews.len()));

            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                egui::Grid::new("numbering_preview_grid")
                    .striped(true)
                    .num_columns(3)
                    .show(ui, |ui| {
                        ui.strong("Fájlnév");
                        ui.strong("Régi");
                        ui.strong("Új");
                        ui.end_row();
                        for row in previews.iter().take(200) {
                            ui.label(&row.file_name);
                            let old_fmt = if row.old_total.is_empty() {
                                row.old_track.clone()
                            } else {
                                format!("{}/{}", row.old_track, row.old_total)
                            };
                            let new_fmt = if app.dialogs.numbering.save_total {
                                format!("{}/{}", row.new_track, row.new_total)
                            } else {
                                row.new_track.clone()
                            };
                            ui.label(old_fmt);
                            ui.label(
                                egui::RichText::new(new_fmt)
                                    .monospace()
                                    .color(egui::Color32::from_rgb(100, 200, 130)),
                            );
                            ui.end_row();
                        }
                    });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!previews.is_empty(), egui::Button::new("Alkalmazás"))
                    .clicked()
                {
                    should_apply = true;
                }
                if ui.button("Bezárás").clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if should_apply {
        let target_ids: Vec<u64> = app
            .target_tracks_for_tool()
            .iter()
            .map(|t| t.id)
            .collect();
        let before = app.capture_snapshots(&target_ids);
        let mut id_to_pos: HashMap<u64, usize> = HashMap::new();
        for (pos, id) in target_ids.iter().enumerate() {
            id_to_pos.insert(*id, pos);
        }
        let mut refs: Vec<(usize, &mut crate::core::model::Track)> = app
            .tracks
            .iter_mut()
            .filter_map(|t| id_to_pos.get(&t.id).map(|&pos| (pos, t)))
            .collect();
        refs.sort_by_key(|(pos, _)| *pos);
        let mut ordered: Vec<&mut crate::core::model::Track> =
            refs.into_iter().map(|(_, t)| t).collect();
        let count = ordered.len();
        apply_track_numbering(&mut ordered, &app.dialogs.numbering);
        app.push_history("Sorszámozás", before, None);
        app.editor_sync_needed = true;
        app.view_dirty = true;
        app.sort_needed = true;
        app.status_message = format!("{count} sáv sorszámozva (Ctrl+S a mentéshez).");
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_batch_actions(app: &mut KrateApp, ctx: &egui::Context) {
    let mut open = true;
    let mut should_apply_single = false;
    let mut should_apply_group: Option<ActionGroup> = None;

    egui::Window::new("Batch Actionök és Action-láncok")
        .open(&mut open)
        .default_width(720.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Case, "Kis/Nagybetű");
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Trim, "Szóközök vágása");
                ui.selectable_value(&mut app.dialogs.batch_tab, BatchTab::Regex, "Regex csere");
                ui.selectable_value(
                    &mut app.dialogs.batch_tab,
                    BatchTab::Format,
                    "Mező formázás",
                );
                ui.selectable_value(
                    &mut app.dialogs.batch_tab,
                    BatchTab::Groups,
                    "Action-láncok",
                );
            });
            ui.separator();

            if app.dialogs.batch_tab == BatchTab::Groups {
                show_action_groups_tab(app, ui, &mut should_apply_group);
                return;
            }

            match app.dialogs.batch_tab {
                BatchTab::Case => {
                    render_target_combo(ui, "Célmező:", &mut app.dialogs.batch_target);
                    ui.horizontal_wrapped(|ui| {
                        for mode in [
                            CaseMode::TitleCase,
                            CaseMode::Upper,
                            CaseMode::Lower,
                            CaseMode::SentenceCase,
                        ] {
                            ui.radio_value(&mut app.dialogs.batch_case_mode, mode, mode.label());
                        }
                    });
                }
                BatchTab::Trim => {
                    render_target_combo(ui, "Célmező:", &mut app.dialogs.batch_target);
                    ui.checkbox(
                        &mut app.dialogs.batch_collapse_spaces,
                        "Többszörös belső szóközök összevonása egyre",
                    );
                }
                BatchTab::Regex => {
                    render_target_combo(ui, "Célmező:", &mut app.dialogs.batch_target);
                    egui::Grid::new("regex_inputs").num_columns(2).show(ui, |ui| {
                        ui.label("Regex minta:");
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.batch_regex_pattern)
                                .desired_width(340.0)
                                .hint_text(r"pl. \s*\(feat\..*\)"),
                        );
                        ui.end_row();
                        ui.label("Csere erre:");
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.batch_regex_replacement)
                                .desired_width(340.0),
                        );
                        ui.end_row();
                    });
                    ui.checkbox(
                        &mut app.dialogs.batch_regex_case_insensitive,
                        "Kis- és nagybetű érzéketlen",
                    );
                }
                BatchTab::Format => {
                    ui.horizontal(|ui| {
                        ui.label("Célmező:");
                        egui::ComboBox::from_id_salt("format_target_combo")
                            .selected_text(app.dialogs.batch_format_target.label())
                            .show_ui(ui, |ui| {
                                for k in FieldKey::ALL {
                                    ui.selectable_value(
                                        &mut app.dialogs.batch_format_target,
                                        k,
                                        k.label(),
                                    );
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label("Formátum minta:");
                        ui.add(
                            egui::TextEdit::singleline(&mut app.dialogs.batch_format_template)
                                .desired_width(340.0),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Példák:");
                        if ui.small_button("%artist% → Album előadó").clicked() {
                            app.dialogs.batch_format_target = FieldKey::AlbumArtist;
                            app.dialogs.batch_format_template = "%artist%".to_string();
                        }
                        if ui.small_button("%artist% - %title% → Cím").clicked() {
                            app.dialogs.batch_format_target = FieldKey::Title;
                            app.dialogs.batch_format_template = "%artist% - %title%".to_string();
                        }
                    });
                }
                BatchTab::Groups => unreachable!(),
            }

            ui.separator();
            let action = app.dialogs.current_batch_action();
            let targets = app.target_tracks_for_tool();
            match preview_batch_action(&targets, &action) {
                Ok(changes) => {
                    ui.label(format!("Élő előnézet ({} mezőmódosítás):", changes.len()));
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        egui::Grid::new("batch_preview_grid")
                            .striped(true)
                            .num_columns(4)
                            .show(ui, |ui| {
                                ui.strong("Fájl");
                                ui.strong("Mező");
                                ui.strong("Régi");
                                ui.strong("Új");
                                ui.end_row();
                                for ch in changes.iter().take(150) {
                                    ui.label(&ch.file_name);
                                    ui.label(ch.field.label());
                                    ui.label(&ch.old_value);
                                    ui.label(
                                        egui::RichText::new(&ch.new_value)
                                            .color(egui::Color32::from_rgb(100, 200, 130)),
                                    );
                                    ui.end_row();
                                }
                            });
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !changes.is_empty(),
                                egui::Button::new(format!("Alkalmazás ({} módosítás)", changes.len())),
                            )
                            .clicked()
                        {
                            should_apply_single = true;
                        }
                        if ui
                            .button("+ Hozzáadás az Action-lánchoz")
                            .on_hover_text("Hozzáadja ezt a lépést az Action-láncok fülön szerkesztett lánchoz")
                            .clicked()
                        {
                            app.dialogs.draft_group_actions.push(action.clone());
                            app.dialogs.batch_tab = BatchTab::Groups;
                        }
                        if ui.button("Bezárás").clicked() {
                            app.dialogs.active = ActiveDialog::None;
                        }
                    });
                }
                Err(err) => {
                    ui.label(
                        egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)),
                    );
                }
            }
        });

    if should_apply_single {
        let action = app.dialogs.current_batch_action();
        let target_ids: Vec<u64> = app.target_tracks_for_tool().iter().map(|t| t.id).collect();
        let id_set: HashSet<u64> = target_ids.iter().copied().collect();
        let before = app.capture_snapshots(&target_ids);
        match apply_batch_action(&mut app.tracks, &id_set, &action) {
            Ok(count) => {
                app.push_history("Batch Action", before, None);
                app.editor_sync_needed = true;
                app.view_dirty = true;
                app.sort_needed = true;
                app.status_message =
                    format!("Batch Action: {count} mező frissítve (Ctrl+S a mentéshez).");
                app.dialogs.active = ActiveDialog::None;
            }
            Err(err) => {
                app.dialogs.batch_error = Some(err);
            }
        }
    } else if let Some(group) = should_apply_group {
        let target_ids: Vec<u64> = app.target_tracks_for_tool().iter().map(|t| t.id).collect();
        let id_set: HashSet<u64> = target_ids.iter().copied().collect();
        let before = app.capture_snapshots(&target_ids);
        match apply_action_group(&mut app.tracks, &id_set, &group) {
            Ok(count) => {
                app.push_history(format!("Action-lánc: {}", group.name), before, None);
                app.editor_sync_needed = true;
                app.view_dirty = true;
                app.sort_needed = true;
                app.status_message = format!(
                    "Action-lánc ('{}'): {count} mezőmódosítás végrehajtva.",
                    group.name
                );
                app.dialogs.active = ActiveDialog::None;
            }
            Err(err) => {
                app.dialogs.batch_error = Some(err);
            }
        }
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_action_groups_tab(
    app: &mut KrateApp,
    ui: &mut egui::Ui,
    should_apply_group: &mut Option<ActionGroup>,
) {
    let groups_len = app.settings.action_groups.len();
    if app.dialogs.selected_group_idx >= groups_len && groups_len > 0 {
        app.dialogs.selected_group_idx = groups_len - 1;
    }

    ui.columns(2, |cols| {
        cols[0].strong("Mentett Action-láncok:");
        egui::ScrollArea::vertical()
            .id_salt("action_groups_list")
            .max_height(210.0)
            .show(&mut cols[0], |ui| {
                for (idx, grp) in app.settings.action_groups.iter().enumerate() {
                    if ui
                        .selectable_label(app.dialogs.selected_group_idx == idx, &grp.name)
                        .clicked()
                    {
                        app.dialogs.selected_group_idx = idx;
                    }
                }
            });

        cols[0].horizontal(|ui| {
            if ui
                .add_enabled(
                    groups_len > 0,
                    egui::Button::new("Kiválasztott lánc futtatása"),
                )
                .clicked()
            {
                *should_apply_group = Some(
                    app.settings.action_groups[app.dialogs.selected_group_idx].clone(),
                );
            }
            if ui
                .add_enabled(groups_len > 1, egui::Button::new("Törlés"))
                .clicked()
            {
                app.settings
                    .action_groups
                    .remove(app.dialogs.selected_group_idx);
                if app.dialogs.selected_group_idx >= app.settings.action_groups.len() {
                    app.dialogs.selected_group_idx = app.settings.action_groups.len().saturating_sub(1);
                }
            }
            if ui.small_button("Alapértelmezettek").clicked() {
                app.settings.action_groups = default_action_groups();
                app.dialogs.selected_group_idx = 0;
            }
        });

        cols[1].strong("Lánc lépései / Új lánc összeállítása:");
        if let Some(grp) = app.settings.action_groups.get(app.dialogs.selected_group_idx) {
            cols[1].label(egui::RichText::new("Kiválasztott lánc lépései:").small());
            for (i, act) in grp.actions.iter().enumerate() {
                cols[1].label(format!("{}. {}", i + 1, act.describe()));
            }
        }
        cols[1].separator();
        cols[1].label(egui::RichText::new("Új lánc vázlata (lépések hozzáadása a többi fülről):").small());
        let mut remove_draft_idx: Option<usize> = None;
        for (i, act) in app.dialogs.draft_group_actions.iter().enumerate() {
            cols[1].horizontal(|ui| {
                ui.label(format!("{}. {}", i + 1, act.describe()));
                if small_icon_button(ui, IconKind::Clear, true).clicked() {
                    remove_draft_idx = Some(i);
                }
            });
        }
        if let Some(idx) = remove_draft_idx {
            app.dialogs.draft_group_actions.remove(idx);
        }

        cols[1].horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.draft_group_name)
                    .desired_width(180.0)
                    .hint_text("Új lánc neve..."),
            );
            let can_save = !app.dialogs.draft_group_name.trim().is_empty()
                && !app.dialogs.draft_group_actions.is_empty();
            if ui
                .add_enabled(can_save, egui::Button::new("Lánc mentése"))
                .clicked()
            {
                let grp = ActionGroup {
                    name: app.dialogs.draft_group_name.trim().to_string(),
                    actions: std::mem::take(&mut app.dialogs.draft_group_actions),
                };
                app.dialogs.draft_group_name.clear();
                app.settings.action_groups.push(grp);
                app.dialogs.selected_group_idx = app.settings.action_groups.len() - 1;
            }
        });
    });

    if let Some(err) = &app.dialogs.batch_error {
        ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
    }
}

fn render_target_combo(ui: &mut egui::Ui, label: &str, target: &mut FieldTarget) {
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt("batch_field_target")
            .selected_text(target.label())
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    target,
                    FieldTarget::AllTextFields,
                    FieldTarget::AllTextFields.label(),
                );
                for k in FieldKey::ALL {
                    ui.selectable_value(target, FieldTarget::Single(k), k.label());
                }
            });
    });
}

fn show_musicbrainz_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let mut open = true;
    let mut should_apply_release = false;

    egui::Window::new("MusicBrainz & Cover Art Archive keresés")
        .open(&mut open)
        .default_width(820.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Előadó:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.mb_artist_query)
                        .desired_width(180.0),
                );
                ui.label("Album:");
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.mb_album_query)
                        .desired_width(210.0),
                );
                ui.checkbox(&mut app.dialogs.mb_fetch_cover, "Borító letöltése");
                if ui
                    .add_enabled(!app.dialogs.mb_loading, egui::Button::new("Keresés"))
                    .clicked()
                {
                    app.dialogs.mb_loading = true;
                    app.dialogs.mb_error = None;
                    app.dialogs.mb_selected_detail = None;
                    app.dialogs.mb_cover = None;
                    app.worker.send(WorkerCommand::SearchMusicBrainz {
                        artist: app.dialogs.mb_artist_query.clone(),
                        album: app.dialogs.mb_album_query.clone(),
                    });
                }
            });

            if app.dialogs.mb_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Lekérdezés a MusicBrainz / Cover Art Archive szerverről...");
                });
            }
            if let Some(err) = &app.dialogs.mb_error {
                ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(225, 80, 80)));
            }

            ui.separator();

            ui.columns(2, |cols| {
                cols[0].strong("Találatok (kattints a részletekért):");
                egui::ScrollArea::vertical()
                    .id_salt("mb_results_scroll")
                    .max_height(280.0)
                    .show(&mut cols[0], |ui| {
                        let mut fetch_id: Option<String> = None;
                        for rel in &app.dialogs.mb_results {
                            let selected = app
                                .dialogs
                                .mb_selected_detail
                                .as_ref()
                                .is_some_and(|d| d.id == rel.id);
                            let label = format!(
                                "[{}%] {} — {} ({} {}) [{} sáv]",
                                rel.score,
                                rel.artist,
                                rel.title,
                                rel.date,
                                rel.country,
                                rel.track_count
                            );
                            if ui.selectable_label(selected, label).clicked() {
                                fetch_id = Some(rel.id.clone());
                            }
                        }
                        if let Some(mbid) = fetch_id {
                            app.dialogs.mb_loading = true;
                            app.dialogs.mb_error = None;
                            app.dialogs.mb_track_offset = 0;
                            app.worker.send(WorkerCommand::FetchMusicBrainzRelease {
                                mbid,
                                fetch_cover: app.dialogs.mb_fetch_cover,
                            });
                        }
                    });

                cols[1].strong("Sáv-párosítás és kiadás részletei:");
                if let Some(detail) = &app.dialogs.mb_selected_detail {
                    cols[1].label(format!("{} — {} ({})", detail.artist, detail.title, detail.year));
                    if let Some(art) = &app.dialogs.mb_cover {
                        cols[1].label(format!(
                            "Cover Art Archive: {}×{} px ({} KB)",
                            art.width.unwrap_or(0),
                            art.height.unwrap_or(0),
                            art.size_kb()
                        ));
                        cols[1].checkbox(&mut app.dialogs.mb_apply_cover, "Borító beágyazása is");
                    } else if app.dialogs.mb_fetch_cover {
                        cols[1].label(
                            egui::RichText::new("Ehhez a kiadáshoz nincs elérhető borító a CAA-ban.")
                                .small()
                                .color(cols[1].visuals().weak_text_color()),
                        );
                    }

                    let max_offset = detail.tracks.len().saturating_sub(1);
                    cols[1].horizontal(|ui| {
                        ui.label("Kezdő sáv eltolás:");
                        ui.add(
                            egui::DragValue::new(&mut app.dialogs.mb_track_offset)
                                .range(0..=max_offset),
                        );
                    });

                    cols[1].separator();
                    let local_len = app.dialogs.mb_local_track_ids.len();
                    let mut swap_pair: Option<(usize, usize)> = None;

                    egui::ScrollArea::vertical()
                        .id_salt("mb_tracks_scroll")
                        .max_height(210.0)
                        .show(&mut cols[1], |ui| {
                            for pos in 0..local_len {
                                let local_id = app.dialogs.mb_local_track_ids[pos];
                                let local_name = app
                                    .track_index_by_id
                                    .get(&local_id)
                                    .map(|&idx| app.tracks[idx].file_name.as_str())
                                    .unwrap_or("?");
                                let mb_idx = pos + app.dialogs.mb_track_offset;
                                let mb_label = detail
                                    .tracks
                                    .get(mb_idx)
                                    .map(|tr| format!("{}.{:02} {}", tr.disc, tr.position, tr.title))
                                    .unwrap_or_else(|| "(nincs párosított sáv)".to_string());

                                ui.horizontal(|ui| {
                                    if small_icon_button(ui, IconKind::ArrowUp, pos > 0).clicked() {
                                        swap_pair = Some((pos, pos - 1));
                                    }
                                    if small_icon_button(
                                        ui,
                                        IconKind::ArrowDown,
                                        pos + 1 < local_len,
                                    )
                                    .clicked()
                                    {
                                        swap_pair = Some((pos, pos + 1));
                                    }
                                    ui.label(format!("{local_name}  →  {mb_label}"));
                                });
                            }
                        });

                    if let Some((a, b)) = swap_pair {
                        app.dialogs.mb_local_track_ids.swap(a, b);
                    }
                } else {
                    cols[1].label("Válassz egy kiadást a bal oldali listából.");
                }
            });

            ui.separator();
            let target_count = app.dialogs.mb_local_track_ids.len();
            let can_apply = app.dialogs.mb_selected_detail.is_some() && target_count > 0;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        can_apply,
                        egui::Button::new(format!("Alkalmazás ({target_count} sávra)")),
                    )
                    .clicked()
                {
                    should_apply_release = true;
                }
                if ui.button("Bezárás").clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if should_apply_release {
        if let Some(detail) = app.dialogs.mb_selected_detail.clone() {
            let target_ids = app.dialogs.mb_local_track_ids.clone();
            let before = app.capture_snapshots(&target_ids);
            let offset = app.dialogs.mb_track_offset;
            let apply_cover = app.dialogs.mb_apply_cover;
            let cover_opt = app.dialogs.mb_cover.clone();
            let mut updated = 0usize;

            for (pos, track_id) in target_ids.into_iter().enumerate() {
                if let Some(&idx) = app.track_index_by_id.get(&track_id) {
                    let tr = &mut app.tracks[idx];
                    tr.current_tags.album = detail.title.clone();
                    tr.current_tags.album_artist = detail.artist.clone();
                    if !detail.year.is_empty() {
                        tr.current_tags.year = detail.year.clone();
                    }
                    tr.current_tags.disc_total = detail.disc_total.to_string();

                    if let Some(mb_tr) = detail.tracks.get(pos + offset) {
                        tr.current_tags.title = mb_tr.title.clone();
                        tr.current_tags.artist = mb_tr.artist.clone();
                        tr.current_tags.track = format!("{:02}", mb_tr.position);
                        tr.current_tags.track_total = format!("{:02}", mb_tr.total_in_disc);
                        tr.current_tags.disc = mb_tr.disc.to_string();
                    }
                    if apply_cover && let Some(art) = &cover_opt {
                        tr.cover_edit = CoverEdit::Modified(Some(art.clone()));
                    }
                    updated += 1;
                }
            }
            app.push_history("MusicBrainz tagelés", before, None);
            app.cover_texture = None;
            app.editor_sync_needed = true;
            app.view_dirty = true;
            app.sort_needed = true;
            app.status_message =
                format!("MusicBrainz adatok alkalmazva {updated} sávra (Ctrl+S a mentéshez).");
        }
        app.dialogs.active = ActiveDialog::None;
    } else if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

fn show_columns_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let mut open = true;
    egui::Window::new("Oszlopok testreszabása")
        .open(&mut open)
        .default_width(320.0)
        .resizable(false)
        .show(ctx, |ui| {
            let len = app.settings.columns.len();
            let mut swap_action: Option<(usize, usize)> = None;

            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for idx in 0..len {
                    ui.horizontal(|ui| {
                        let col = &mut app.settings.columns[idx];
                        ui.checkbox(&mut col.visible, col.id.label());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if small_icon_button(ui, IconKind::ArrowDown, idx + 1 < len).clicked()
                            {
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
                app.settings.columns.swap(a, b);
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Alapértelmezett sorrend").clicked() {
                    app.settings.reset_columns();
                }
                if ui.button("Bezárás").clicked() {
                    app.dialogs.active = ActiveDialog::None;
                }
            });
        });

    if !open {
        app.dialogs.active = ActiveDialog::None;
    }
}
