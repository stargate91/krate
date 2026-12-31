use eframe::egui;

use crate::core::pattern::{
    preview_filename_to_filename_with_rules, preview_tag_to_filename_with_rules,
};
use crate::ui::dialogs::{PatternHelperKind, format_pattern_field_with_kind};
use crate::ui::{ActiveDialog, KrateApp};

use super::{
    dispatch_rename_jobs, render_pattern_footer_docked, render_rename_preview_grid,
    show_pattern_dialog_window,
};

pub fn show_tag_to_filename(app: &mut KrateApp, ctx: &egui::Context) {
    app.dialogs.patterns.sync_active("tag_to_filename");
    let s = app.strings();
    let mut open = true;
    let mut should_rename = false;
    let mut close_clicked = false;
    let compact_w = 480.0;

    let cache_key = (
        app.ui_rev,
        app.settings.patterns.tag_to_filename_pattern.clone(),
        app.settings.patterns.pad_track_in_pattern,
        app.settings.io.filename_char_replacements.clone(),
    );
    let previews = {
        let ws = &app.ws;
        let pat = &app.settings.patterns.tag_to_filename_pattern;
        let pad = app.settings.patterns.pad_track_in_pattern;
        let rules = &app.settings.io.filename_char_replacements;
        app.dialogs
            .patterns
            .t2f_preview
            .get_or_compute(cache_key, || {
                let targets = ws.target_tracks_for_tool();
                preview_tag_to_filename_with_rules(&targets, pat, pad, rules)
            })
            .clone()
    };
    let changed_count = previews
        .iter()
        .filter(|p| p.changed && p.error.is_none())
        .count();
    let error_count = previews.iter().filter(|p| p.error.is_some()).count();
    let can_apply = changed_count > 0 && error_count == 0 && !app.worker_status.renaming;
    let expanded_now = app.dialogs.patterns.preview_expanded;

    show_pattern_dialog_window(
        ctx,
        "tag_to_filename_v4",
        s.dlg_t2f_title,
        &mut open,
        expanded_now,
        compact_w,
        [700.0, 440.0],
        |ui| {
            ui.label("Format string:");
            let edit_w = ui.available_width();
            let resp = format_pattern_field_with_kind(
                ui,
                "t2f_fmt",
                &mut app.settings.patterns.tag_to_filename_pattern,
                edit_w,
                &app.settings.history.pattern_history,
                &mut app.settings.presets.favorite_patterns,
                PatternHelperKind::FullTagsAndFunctions,
            );
            if resp.lost_focus()
                && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter))
                && can_apply
            {
                should_rename = true;
            }

            ui.add_space(4.0);
            if let Some(first) = previews.first() {
                let tokens = rack_ui::theme_tokens(ctx);
                if let Some(err) = &first.error {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("{} ({err})", first.new_name))
                                .small()
                                .color(tokens.danger),
                        )
                        .truncate(),
                    );
                } else {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&first.new_name)
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        )
                        .truncate(),
                    );
                }
            }
            if error_count > 0 {
                ui.label(
                    egui::RichText::new(format!("{error_count} error(s) — {}", s.dlg_t2f_fix_collisions))
                        .small()
                        .color(rack_ui::theme_tokens(ctx).danger),
                );
            }

            let ok_lbl = if changed_count > 1 {
                format!("{} ({changed_count})", s.btn_ok)
            } else {
                s.btn_ok.to_string()
            };
            let footer = render_pattern_footer_docked(
                ui,
                "t2f_footer_panel",
                s,
                &mut app.dialogs.patterns.preview_expanded,
                can_apply,
                &ok_lbl,
            );
            should_rename |= footer.ok_clicked;
            close_clicked |= footer.cancel_clicked;

            if expanded_now {
                ui.add_space(4.0);
                render_rename_preview_grid(ui, s, "t2f_preview_grid", &previews);
            }
        },
    );

    if should_rename {
        let pat = app.settings.patterns.tag_to_filename_pattern.clone();
        dispatch_rename_jobs(app, previews, Some(pat), true);
        app.dialogs.patterns.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    } else if !open || close_clicked {
        app.dialogs.patterns.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    }
}

pub fn show_filename_to_filename(app: &mut KrateApp, ctx: &egui::Context) {
    app.dialogs.patterns.sync_active("filename_to_filename");
    let s = app.strings();
    let mut open = true;
    let mut should_rename = false;
    let mut close_clicked = false;
    let compact_w = 480.0;

    let cache_key = (
        app.ui_rev,
        app.settings.patterns.f2f_from_pattern.clone(),
        app.settings.patterns.f2f_to_pattern.clone(),
        app.settings.io.filename_char_replacements.clone(),
    );
    let preview_res = {
        let ws = &app.ws;
        let from_pat = &app.settings.patterns.f2f_from_pattern;
        let to_pat = &app.settings.patterns.f2f_to_pattern;
        let rules = &app.settings.io.filename_char_replacements;
        app.dialogs
            .patterns
            .f2f_preview
            .get_or_compute(cache_key, || {
                let targets = ws.target_tracks_for_tool();
                preview_filename_to_filename_with_rules(&targets, from_pat, to_pat, rules)
            })
            .clone()
    };

    let (changed_count, error_count) = match &preview_res {
        Ok(list) => (
            list.iter()
                .filter(|p| p.changed && p.error.is_none())
                .count(),
            list.iter().filter(|p| p.error.is_some()).count(),
        ),
        Err(_) => (0, 1),
    };
    let can_apply = changed_count > 0 && error_count == 0 && !app.worker_status.renaming;
    let expanded_now = app.dialogs.patterns.preview_expanded;

    show_pattern_dialog_window(
        ctx,
        "filename_to_filename_v4",
        s.dlg_f2f_title,
        &mut open,
        expanded_now,
        compact_w,
        [700.0, 440.0],
        |ui| {
            let edit_w = ui.available_width();
            ui.label(s.dlg_f2f_from_lbl);
            format_pattern_field_with_kind(
                ui,
                "f2f_from_fmt",
                &mut app.settings.patterns.f2f_from_pattern,
                edit_w,
                &app.settings.history.pattern_history,
                &mut app.settings.presets.favorite_patterns,
                PatternHelperKind::PositionalRename,
            );
            ui.add_space(4.0);
            ui.label(s.dlg_f2f_to_lbl);
            let to_resp = format_pattern_field_with_kind(
                ui,
                "f2f_to_fmt",
                &mut app.settings.patterns.f2f_to_pattern,
                edit_w,
                &app.settings.history.pattern_history,
                &mut app.settings.presets.favorite_patterns,
                PatternHelperKind::PositionalRename,
            );
            if to_resp.lost_focus()
                && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter))
                && can_apply
            {
                should_rename = true;
            }

            ui.add_space(4.0);
            let tokens = rack_ui::theme_tokens(ctx);
            match &preview_res {
                Ok(previews) => {
                    if let Some(first) = previews.first() {
                        if let Some(err) = &first.error {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("{} ({err})", first.new_name))
                                        .small()
                                        .color(tokens.danger),
                                )
                                .truncate(),
                            );
                        } else {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "{}  ->  {}",
                                        first.old_name, first.new_name
                                    ))
                                    .small()
                                    .color(ui.visuals().weak_text_color()),
                                )
                                .truncate(),
                            );
                        }
                    }
                }
                Err(err) => {
                    ui.label(egui::RichText::new(err).small().color(tokens.danger));
                }
            }

            let ok_lbl = if changed_count > 1 {
                format!("{} ({changed_count})", s.btn_ok)
            } else {
                s.btn_ok.to_string()
            };
            let footer = render_pattern_footer_docked(
                ui,
                "f2f_footer_panel",
                s,
                &mut app.dialogs.patterns.preview_expanded,
                can_apply,
                &ok_lbl,
            );
            should_rename |= footer.ok_clicked;
            close_clicked |= footer.cancel_clicked;

            if expanded_now && let Ok(previews) = &preview_res {
                ui.add_space(4.0);
                render_rename_preview_grid(ui, s, "f2f_preview_grid", previews);
            }
        },
    );

    if should_rename && let Ok(previews) = preview_res {
        let to_pat = app.settings.patterns.f2f_to_pattern.clone();
        dispatch_rename_jobs(app, previews, Some(to_pat), false);
        app.dialogs.patterns.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    } else if !open || close_clicked {
        app.dialogs.patterns.preview_expanded = false;
        app.dialogs.active = ActiveDialog::None;
    }
}

