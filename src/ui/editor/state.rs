use crate::core::model::{FieldKey, Track};
use crate::core::settings::{TagInputKind, TagPanelFieldDef};
use crate::ui::KrateApp;

const GENRE_PRESETS: &[&str] = &[
    "Alternative",
    "Ambient",
    "Blues",
    "Classical",
    "Country",
    "Dance",
    "Electronic",
    "Folk",
    "Funk",
    "Hip-Hop",
    "House",
    "Indie",
    "Jazz",
    "Metal",
    "Pop",
    "Punk",
    "R&B",
    "Reggae",
    "Rock",
    "Soul",
    "Soundtrack",
    "Synthwave",
    "Techno",
];

fn aggregate_field_dyn(tracks: &[&Track], field_name: &str) -> (String, bool) {
    let Some(first) = tracks.first() else {
        return (String::new(), false);
    };
    let val = first.current_tags.get_any(field_name);
    for t in &tracks[1..] {
        if t.current_tags.get_any(field_name) != val {
            return (String::new(), true);
        }
    }
    (val, false)
}

pub(super) fn sync_editor_buffers(app: &mut KrateApp) {
    app.editor_buffers.clear();
    app.editor_keep.clear();
    app.editor_dirty_fields.clear();
    app.editor_extra_dirty = false;
    if app.ws.selected_ids.is_empty() {
        app.editor_sync_needed = false;
        return;
    }

    let selected: Vec<&Track> = app
        .ws
        .selected_ids
        .iter()
        .filter_map(|id| app.ws.track_by_id(*id))
        .collect();

    app.editor_extra_dirty = selected.iter().any(|t| !t.extra_diffs().is_empty());

    for def in &app.settings.tag_panel_fields {
        let key = def.field_name.trim().to_ascii_uppercase();
        if key.is_empty() {
            continue;
        }
        let (mut val, mut keep) = aggregate_field_dyn(&selected, &key);
        let dv = def.default_value.trim();
        if !dv.is_empty() {
            if dv.eq_ignore_ascii_case("<blank>") && keep {
                val.clear();
                keep = false;
            } else if !dv.eq_ignore_ascii_case("<keep>")
                && !dv.eq_ignore_ascii_case("<blank>")
                && val.is_empty()
                && !keep
                && def.kind != TagInputKind::ReadOnlyInfo
                && def.kind != TagInputKind::Heading
            {
                val = dv.to_string();
            }
        }
        if is_field_dirty_in_tracks(&selected, &key) {
            app.editor_dirty_fields.insert(key.clone());
        }
        app.editor_buffers.insert(key.clone(), val);
        app.editor_keep.insert(key, keep);
    }
    app.editor_sync_needed = false;
}

fn is_field_dirty_in_tracks(tracks: &[&Track], field_name: &str) -> bool {
    if let Some(fk) = FieldKey::from_name(field_name) {
        tracks.iter().any(|t| t.is_field_dirty(fk))
    } else {
        tracks
            .iter()
            .any(|t| t.current_tags.get_extra_joined(field_name) != t.original_tags.get_extra_joined(field_name))
    }
}

pub(super) fn is_field_dirty_in_selection(app: &KrateApp, field_name: &str) -> bool {
    app.editor_dirty_fields.contains(field_name)
}

pub(super) fn refresh_field_dirty_flag(app: &mut KrateApp, field_name: &str) {
    let dirty = if let Some(fk) = FieldKey::from_name(field_name) {
        app.ws
            .selected_ids
            .iter()
            .any(|id| app.ws.track_by_id(*id).is_some_and(|t| t.is_field_dirty(fk)))
    } else {
        app.ws.selected_ids.iter().any(|id| {
            app.ws.track_by_id(*id).is_some_and(|t| {
                t.current_tags.get_extra_joined(field_name)
                    != t.original_tags.get_extra_joined(field_name)
            })
        })
    };
    if dirty {
        app.editor_dirty_fields.insert(field_name.to_string());
    } else {
        app.editor_dirty_fields.remove(field_name);
    }
    if FieldKey::from_name(field_name).is_none() {
        app.editor_extra_dirty = app.ws.selected_ids.iter().any(|id| {
            app.ws
                .track_by_id(*id)
                .is_some_and(|t| !t.extra_diffs().is_empty())
        });
    }
}

pub(super) fn field_display_label(app: &KrateApp, def: &TagPanelFieldDef) -> String {
    let s = app.strings();
    if let Some(fk) = FieldKey::from_name(&def.field_name) {
        let default_en = match fk {
            FieldKey::Year => "Year / Date",
            _ => fk.label(),
        };
        if def.label.eq_ignore_ascii_case(default_en) || def.label.eq_ignore_ascii_case(fk.label()) {
            return s.field_label(fk).to_string();
        }
    }
    def.label.clone()
}

pub(super) fn apply_field_to_selection(
    app: &mut KrateApp,
    field_name: &str,
    label: &str,
    value: &str,
    coalesce: bool,
) {
    let s = app.strings();
    let mut ids: Vec<u64> = app.ws.selected_ids.iter().copied().collect();
    ids.sort_unstable();
    let coalesce_tag = if coalesce {
        FieldKey::from_name(field_name).map(|fk| (ids.first().copied().unwrap_or(0), fk))
    } else {
        None
    };

    if let Some(tag) = coalesce_tag
        && app.ws.history.matches_coalesce(Some(tag), ids.len())
    {
        for &id in &ids {
            if let Some(tr) = app.ws.track_by_id_mut(id) {
                tr.current_tags.set_any(field_name, value.to_string());
            }
        }
        let after = app.ws.capture_snapshots(&ids);
        if !app.ws.history.update_coalesced_after(tag, after) {
            tracing::warn!(field = %field_name, "Coalesced history entry missing during field edit");
        }
    } else {
        let before = app.ws.capture_snapshots(&ids);
        for &id in &ids {
            if let Some(tr) = app.ws.track_by_id_mut(id) {
                tr.current_tags.set_any(field_name, value.to_string());
            }
        }
        app.ws.push_tag_history(
            format!("{label} {}", s.hist_edit_suffix),
            before,
            coalesce_tag,
        );
    }
    refresh_field_dirty_flag(app, field_name);
    app.ui_rev = app.ui_rev.wrapping_add(1);
}

pub(super) fn revert_field_in_selection(app: &mut KrateApp, field_name: &str, label: &str) {
    let s = app.strings();
    let ids: Vec<u64> = app.ws.selected_ids.iter().copied().collect();
    let before = app.ws.capture_snapshots(&ids);
    for &id in &ids {
        if let Some(tr) = app.ws.track_by_id_mut(id) {
            let orig = tr.original_tags.get_any(field_name);
            tr.current_tags.set_any(field_name, orig);
        }
    }
    app.ws
        .push_tag_history(format!("{label} {}", s.hist_revert_suffix), before, None);
    app.editor_sync_needed = true;
    app.ws.view_dirty = true;
    app.ws.sort_needed = true;
    app.ui_rev = app.ui_rev.wrapping_add(1);
}

pub(super) fn collect_genre_options(app: &KrateApp) -> Vec<String> {
    let mut out: Vec<String> = app.settings.custom_genres.clone();
    if !app.settings.use_only_custom_genres {
        for &g in GENRE_PRESETS {
            if !out.iter().any(|existing| existing.eq_ignore_ascii_case(g)) {
                out.push(g.to_string());
            }
        }
    }
    out
}

pub(super) fn collect_field_history_values(app: &KrateApp, field_name: &str) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    for tr in app.ws.tracks.iter().take(5000) {
        let v = tr.current_tags.get_any(field_name);
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            seen.insert(trimmed.to_string());
            if seen.len() >= 80 {
                break;
            }
        }
    }
    if seen.len() < 80
        && let Some(ref db) = app.state_db
        && let Ok(db_vals) = db.query_tag_vocab(field_name, "", 80 - seen.len())
    {
        for v in db_vals {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                seen.insert(trimmed.to_string());
            }
        }
    }
    seen.into_iter().collect()
}

