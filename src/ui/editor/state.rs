use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::core::library_db::LibraryDb;
use crate::core::model::{FieldKey, Track};
use crate::core::settings::{AppSettings, GENRE_PRESETS, TagInputKind, TagPanelFieldDef};
use crate::core::workspace::WorkspaceState;
use crate::ui::KrateApp;

pub struct EditorPanelState {
    pub buffers: HashMap<String, String>,
    pub keep: HashMap<String, bool>,
    pub dirty_fields: HashSet<String>,
    pub extra_dirty: bool,
    pub sync_needed: bool,
    pub readonly_cache: HashMap<usize, String>,
    pub readonly_cache_rev: (u64, usize),
    pub field_hist_cache: HashMap<String, (u64, Vec<String>)>,
    pub pending_view_refresh: Option<(Instant, bool)>,
}

impl Default for EditorPanelState {
    fn default() -> Self {
        Self {
            buffers: HashMap::new(),
            keep: HashMap::new(),
            dirty_fields: HashSet::new(),
            extra_dirty: false,
            sync_needed: true,
            readonly_cache: HashMap::new(),
            readonly_cache_rev: (0, 0),
            field_hist_cache: HashMap::new(),
            pending_view_refresh: None,
        }
    }
}

impl EditorPanelState {
    pub fn schedule_view_refresh(&mut self, needs_sort: bool) {
        let prev_sort = self.pending_view_refresh.is_some_and(|(_, s)| s);
        self.pending_view_refresh = Some((
            Instant::now() + Duration::from_millis(200),
            prev_sort || needs_sort,
        ));
    }

    pub fn take_due_view_refresh(&mut self, force: bool) -> Option<bool> {
        let (deadline, needs_sort) = self.pending_view_refresh?;
        if force || Instant::now() >= deadline {
            self.pending_view_refresh = None;
            Some(needs_sort)
        } else {
            None
        }
    }

    pub fn get_or_collect_field_history(
        &mut self,
        ws: &WorkspaceState,
        db: Option<&LibraryDb>,
        field_name: &str,
    ) -> &[String] {
        let rev = ws.content_rev;
        let needs_refresh = self
            .field_hist_cache
            .get(field_name)
            .is_none_or(|(cached_rev, _)| *cached_rev != rev);
        if needs_refresh {
            let vals = collect_field_history_values(ws, db, field_name);
            self.field_hist_cache
                .insert(field_name.to_string(), (rev, vals));
        }
        self.field_hist_cache
            .get(field_name)
            .map(|(_, v)| v.as_slice())
            .unwrap_or(&[])
    }
}

pub(super) fn format_readonly_info_value(
    ws: &WorkspaceState,
    def: &TagPanelFieldDef,
) -> String {
    let expr = if !def.default_value.trim().is_empty() {
        def.default_value.as_str()
    } else {
        def.field_name.as_str()
    };
    let total = ws.selected_ids.len();
    let mut display = String::new();
    for (i, id) in ws.selected_ids.iter().enumerate() {
        if let Some(tr) = ws.track_by_id(*id) {
            let val = crate::core::pattern::format_track_template(tr, i + 1, total, expr, false);
            if i == 0 {
                display = val;
            } else if val != display {
                return "<keep>".to_string();
            }
        }
    }
    display
}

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

pub(super) fn sync_editor_buffers(
    editor: &mut EditorPanelState,
    ws: &WorkspaceState,
    settings: &AppSettings,
) {
    editor.buffers.clear();
    editor.keep.clear();
    editor.dirty_fields.clear();
    editor.extra_dirty = false;
    editor.readonly_cache.clear();
    editor.readonly_cache_rev = (ws.content_rev, ws.selected_ids.len());
    if ws.selected_ids.is_empty() {
        editor.sync_needed = false;
        return;
    }

    let selected: Vec<&Track> = ws
        .selected_ids
        .iter()
        .filter_map(|id| ws.track_by_id(*id))
        .collect();

    editor.extra_dirty = selected.iter().any(|t| !t.extra_diffs().is_empty());

    for (idx, def) in settings.ui.tag_panel_fields.iter().enumerate() {
        if def.kind == TagInputKind::ReadOnlyInfo {
            let val = format_readonly_info_value(ws, def);
            editor.readonly_cache.insert(idx, val);
            continue;
        }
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
            editor.dirty_fields.insert(key.clone());
        }
        editor.buffers.insert(key.clone(), val);
        editor.keep.insert(key, keep);
    }
    editor.sync_needed = false;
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

pub(super) fn is_field_dirty_in_selection(editor: &EditorPanelState, field_name: &str) -> bool {
    editor.dirty_fields.contains(field_name)
}

pub(super) fn refresh_field_dirty_flag(
    editor: &mut EditorPanelState,
    ws: &WorkspaceState,
    field_name: &str,
) {
    let dirty = if let Some(fk) = FieldKey::from_name(field_name) {
        ws.selected_ids
            .iter()
            .any(|id| ws.track_by_id(*id).is_some_and(|t| t.is_field_dirty(fk)))
    } else {
        ws.selected_ids.iter().any(|id| {
            ws.track_by_id(*id).is_some_and(|t| {
                t.current_tags.get_extra_joined(field_name)
                    != t.original_tags.get_extra_joined(field_name)
            })
        })
    };
    if dirty {
        editor.dirty_fields.insert(field_name.to_string());
    } else {
        editor.dirty_fields.remove(field_name);
    }
    if FieldKey::from_name(field_name).is_none() {
        editor.extra_dirty = ws.selected_ids.iter().any(|id| {
            ws.track_by_id(*id)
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
        if ids.len() > 32 {
            app.ws.pending_coalesce_after = Some((tag, ids));
        } else {
            let after = app.ws.capture_snapshots(&ids);
            if !app.ws.history.update_coalesced_after(tag, after) {
                tracing::warn!(field = %field_name, "Coalesced history entry missing during field edit");
            }
        }
        app.ws.bump_drafts_rev();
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
    refresh_field_dirty_flag(&mut app.editor, &app.ws, field_name);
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
    app.editor.sync_needed = true;
    app.ws.view_dirty = true;
    app.ws.sort_needed = true;
    app.ui_rev = app.ui_rev.wrapping_add(1);
}

pub(super) fn collect_genre_options(app: &KrateApp) -> Vec<String> {
    let mut out: Vec<String> = app.settings.presets.custom_genres.clone();
    if !app.settings.presets.use_only_custom_genres {
        for &g in GENRE_PRESETS {
            if !out.iter().any(|existing| existing.eq_ignore_ascii_case(g)) {
                out.push(g.to_string());
            }
        }
    }
    out
}

pub(super) fn collect_field_history_values(
    ws: &WorkspaceState,
    db: Option<&LibraryDb>,
    field_name: &str,
) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    for tr in ws.tracks.iter().take(5000) {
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
        && let Some(db) = db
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

