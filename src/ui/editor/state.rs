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
    if app.selected_ids.is_empty() {
        app.editor_sync_needed = false;
        return;
    }

    let selected: Vec<&Track> = app
        .selected_ids
        .iter()
        .filter_map(|id| app.track_index_by_id.get(id).map(|&i| &app.tracks[i]))
        .collect();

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
        app.editor_buffers.insert(key.clone(), val);
        app.editor_keep.insert(key, keep);
    }
    app.editor_sync_needed = false;
}

pub(super) fn is_field_dirty_in_selection(app: &KrateApp, field_name: &str) -> bool {
    app.selected_ids.iter().any(|id| {
        app.track_index_by_id.get(id).is_some_and(|&idx| {
            let t = &app.tracks[idx];
            t.current_tags.get_any(field_name) != t.original_tags.get_any(field_name)
        })
    })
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
    let mut ids: Vec<u64> = app.selected_ids.iter().copied().collect();
    ids.sort_unstable();
    let before = app.capture_snapshots(&ids);
    for &id in &ids {
        if let Some(&idx) = app.track_index_by_id.get(&id) {
            app.tracks[idx]
                .current_tags
                .set_any(field_name, value.to_string());
        }
    }
    let coalesce_tag = if coalesce {
        FieldKey::from_name(field_name).map(|fk| (ids.first().copied().unwrap_or(0), fk))
    } else {
        None
    };
    app.push_tag_history(
        format!("{label} {}", s.hist_edit_suffix),
        before,
        coalesce_tag,
    );
}

pub(super) fn revert_field_in_selection(app: &mut KrateApp, field_name: &str, label: &str) {
    let s = app.strings();
    let ids: Vec<u64> = app.selected_ids.iter().copied().collect();
    let before = app.capture_snapshots(&ids);
    for &id in &ids {
        if let Some(&idx) = app.track_index_by_id.get(&id) {
            let orig = app.tracks[idx].original_tags.get_any(field_name);
            app.tracks[idx].current_tags.set_any(field_name, orig);
        }
    }
    app.push_tag_history(format!("{label} {}", s.hist_revert_suffix), before, None);
    app.editor_sync_needed = true;
    app.view_dirty = true;
    app.sort_needed = true;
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
    for tr in app.tracks.iter().take(5000) {
        let v = tr.current_tags.get_any(field_name);
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            seen.insert(trimmed.to_string());
            if seen.len() >= 80 {
                break;
            }
        }
    }
    seen.into_iter().collect()
}

