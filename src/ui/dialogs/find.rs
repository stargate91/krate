use eframe::egui;
use regex::RegexBuilder;

use crate::core::model::{FieldKey, Track};
use crate::ui::dialogs::{dialog_footer, dialog_window};
use crate::ui::{ActiveDialog, KrateApp, PendingSelectionAction};

#[derive(Default)]
pub struct FindDialogState {
    pub query: String,
    pub match_case: bool,
    pub use_regex: bool,
    pub focus_requested: bool,
    pub status_note: Option<String>,
}

fn track_matches_find(tr: &Track, query: &str, match_case: bool, rx: Option<&regex::Regex>) -> bool {
    let mut fields = vec![
        tr.file_name.as_str(),
        tr.current_tags.title.as_str(),
        tr.current_tags.artist.as_str(),
        tr.current_tags.album.as_str(),
        tr.current_tags.album_artist.as_str(),
        tr.current_tags.composer.as_str(),
        tr.current_tags.year.as_str(),
        tr.current_tags.track.as_str(),
        tr.current_tags.disc.as_str(),
        tr.current_tags.genre.as_str(),
        tr.current_tags.comment.as_str(),
    ];
    for k in FieldKey::ALL {
        let _ = k;
    }
    let check = |hay: &str| -> bool {
        if let Some(re) = rx {
            re.is_match(hay)
        } else if match_case {
            hay.contains(query)
        } else {
            hay.to_lowercase().contains(&query.to_lowercase())
        }
    };
    if fields.drain(..).any(check) {
        return true;
    }
    tr.current_tags
        .extra
        .values()
        .flatten()
        .any(|v| check(v))
}

fn run_find(app: &mut KrateApp, backward: bool) {
    let q = app.dialogs.find.query.trim().to_string();
    if q.is_empty() {
        app.dialogs.find.status_note = Some("Enter text to find.".to_string());
        return;
    }
    let rx = if app.dialogs.find.use_regex {
        match RegexBuilder::new(&q)
            .case_insensitive(!app.dialogs.find.match_case)
            .build()
        {
            Ok(re) => Some(re),
            Err(e) => {
                app.dialogs.find.status_note = Some(format!("Invalid regex: {e}"));
                return;
            }
        }
    } else {
        None
    };

    let vis = &app.ws.visible_indices;
    if vis.is_empty() {
        app.dialogs.find.status_note = Some("No tracks in list.".to_string());
        return;
    }

    let len = vis.len();
    let start_pos = app
        .ws
        .selection_anchor_vis_idx
        .filter(|&p| p < len)
        .or_else(|| {
            vis.iter()
                .position(|&ti| app.ws.selected_ids.contains(&app.ws.tracks[ti].id))
        });

    let mut found: Option<(usize, u64)> = None;
    for step in 1..=len {
        let idx = if backward {
            match start_pos {
                Some(p) => (p + len - (step % len)) % len,
                None => len - step,
            }
        } else {
            match start_pos {
                Some(p) => (p + step) % len,
                None => step - 1,
            }
        };
        let tr = &app.ws.tracks[vis[idx]];
        if track_matches_find(tr, &q, app.dialogs.find.match_case, rx.as_ref()) {
            found = Some((idx, tr.id));
            break;
        }
    }

    if let Some((vis_idx, track_id)) = found {
        app.dialogs.find.status_note = None;
        app.ws.scroll_to_vis_idx = Some(vis_idx);
        app.request_selection_action(PendingSelectionAction::SelectRow {
            vis_idx,
            track_id,
            ctrl: false,
            shift: false,
        });
    } else {
        app.dialogs.find.status_note = Some("No matching track found.".to_string());
    }
}

pub fn show_find_dialog(app: &mut KrateApp, ctx: &egui::Context) {
    let s = app.strings();
    let mut open = true;
    let mut find_next = false;
    let mut find_prev = false;
    let mut close = false;

    dialog_window(
        ctx,
        "find_dialog_v1",
        "Find",
        &mut open,
        [400.0, 175.0],
        [340.0, 155.0],
    )
    .maximizable(false)
    .show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label("Find what:");
            let te = ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.find.query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Search in filename & tags..."),
            );
            if app.dialogs.find.focus_requested {
                te.request_focus();
                app.dialogs.find.focus_requested = false;
            }
            if te.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
                find_next = true;
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut app.dialogs.find.match_case, "Match case");
            ui.checkbox(&mut app.dialogs.find.use_regex, "Regular expression");
        });
        if let Some(note) = &app.dialogs.find.status_note {
            ui.label(
                egui::RichText::new(note)
                    .small()
                    .color(rack_ui::theme_tokens(ctx).warn),
            );
        }
        ui.separator();
        dialog_footer(ui, |ui| {
            if ui.button(s.btn_close).clicked() {
                close = true;
            }
            if ui.button("Find Previous").clicked() {
                find_prev = true;
            }
            if ui.button("Find Next").clicked() {
                find_next = true;
            }
        });
    });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }

    if find_next {
        run_find(app, false);
    } else if find_prev {
        run_find(app, true);
    } else if close || !open {
        app.dialogs.active = ActiveDialog::None;
    }
}

