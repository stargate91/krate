use std::collections::HashMap;

use eframe::egui;

use crate::core::i18n::Strings;
use crate::core::model::{CoverArt, FieldKey, Track};
use crate::core::pattern::{EvalState, TemplateContext, eval_template_with_state};
use crate::core::settings::{ColumnDef, ColumnId};
use crate::ui::icons::{IconKind, draw_inline_icon};
use crate::ui::table::interaction::TableCellCache;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_dynamic_cell(
    ui: &mut egui::Ui,
    s: &Strings,
    track: &Track,
    vis_idx: usize,
    row_count: usize,
    col_i: usize,
    col_def: &ColumnDef,
    (dirty_color, error_color): (egui::Color32, egui::Color32),
    cell_cache: &mut TableCellCache,
    loaded_covers: &HashMap<u64, Vec<CoverArt>>,
) {
    ui.style_mut().interaction.selectable_labels = false;
    if let Some(builtin_id) = col_def.builtin_id
        && col_def.value_pattern == builtin_id.default_value_pattern()
    {
        render_cell(ui, s, track, builtin_id, dirty_color, error_color);
        return;
    }

    let key = (track.id, col_i);
    let cached_hit = cell_cache
        .entries
        .get(&key)
        .filter(|(cached_vis, _, _)| *cached_vis == vis_idx);
    let (text_ref, dirty) = if let Some((_, txt, is_d)) = cached_hit {
        (txt.as_str(), *is_d)
    } else {
        let mut eval_state = EvalState::default();
        if let Some(covs) = loaded_covers.get(&track.id) {
            eval_state.set_cached_cover(covs.first().cloned());
        }
        let ctx = TemplateContext::from_track(track, vis_idx + 1, row_count, false);
        let text = eval_template_with_state(ctx, &col_def.value_pattern, &mut eval_state);
        let dirty = col_def
            .edit_field
            .as_deref()
            .is_some_and(|ef| !ef.trim().is_empty() && track.is_field_dirty_any(ef));
        cell_cache.entries.insert(key, (vis_idx, text, dirty));
        let (_, txt, is_d) = cell_cache.entries.get(&key).expect("just inserted");
        (txt.as_str(), *is_d)
    };

    let mut rt = egui::RichText::new(text_ref);
    if col_def.numeric_sort {
        rt = rt.monospace();
    }
    if dirty {
        let resp = ui.label(rt.color(dirty_color));
        if let Some(ef) = col_def.edit_field.as_deref() {
            resp.on_hover_ui(|ui| {
                let orig = track.original_tags.get_any(ef);
                ui.label(format!("{} \"{orig}\"", s.table_diff_original));
            });
        }
    } else {
        ui.label(rt);
    }
}

fn render_cell(
    ui: &mut egui::Ui,
    s: &Strings,
    track: &Track,
    col_id: ColumnId,
    dirty_color: egui::Color32,
    error_color: egui::Color32,
) {
    match col_id {
        ColumnId::Dirty => {
            if let Some(err) = &track.last_error {
                draw_inline_icon(ui, IconKind::Warning, 13.0, error_color).on_hover_ui(|ui| {
                    ui.label(err);
                });
            } else if track.is_dirty() {
                draw_inline_icon(ui, IconKind::DirtyDot, 11.0, dirty_color).on_hover_ui(|ui| {
                    let mut lines: Vec<String> = track
                        .diffs()
                        .into_iter()
                        .map(|d| {
                            format!(
                                "{}: \"{}\" -> \"{}\"",
                                s.field_label(d.field),
                                d.old_value,
                                d.new_value
                            )
                        })
                        .collect();
                    for (name, old_val, new_val) in track.extra_diffs() {
                        lines.push(format!("{name}: \"{old_val}\" -> \"{new_val}\""));
                    }
                    if track.cover_edit.is_dirty() {
                        lines.push(s.table_diff_cover.to_string());
                    }
                    let tip = if lines.is_empty() {
                        s.table_diff_generic.to_string()
                    } else {
                        format!("{}\n{}", s.table_diff_modified_hdr, lines.join("\n"))
                    };
                    ui.label(tip);
                });
            }
        }
        ColumnId::FileName => {
            ui.label(&track.file_name).on_hover_ui(|ui| {
                ui.label(track.path.display().to_string());
            });
        }
        ColumnId::Title => render_tag_cell(ui, s, track, FieldKey::Title, dirty_color, false),
        ColumnId::Artist => render_tag_cell(ui, s, track, FieldKey::Artist, dirty_color, false),
        ColumnId::Album => render_tag_cell(ui, s, track, FieldKey::Album, dirty_color, false),
        ColumnId::AlbumArtist => {
            render_tag_cell(ui, s, track, FieldKey::AlbumArtist, dirty_color, false)
        }
        ColumnId::Composer => render_tag_cell(ui, s, track, FieldKey::Composer, dirty_color, false),
        ColumnId::Year => render_tag_cell(ui, s, track, FieldKey::Year, dirty_color, true),
        ColumnId::Track => {
            let text = track.current_tags.formatted_track();
            let dirty = track.is_field_dirty(FieldKey::Track)
                || track.is_field_dirty(FieldKey::TrackTotal);
            if dirty {
                ui.label(egui::RichText::new(text).monospace().color(dirty_color))
                    .on_hover_ui(|ui| {
                        let orig = track.original_tags.formatted_track();
                        ui.label(format!("{} \"{orig}\"", s.table_diff_original));
                    });
            } else {
                ui.label(egui::RichText::new(text).monospace());
            }
        }
        ColumnId::Genre => render_tag_cell(ui, s, track, FieldKey::Genre, dirty_color, false),
        ColumnId::Duration => {
            ui.label(egui::RichText::new(track.properties.formatted_duration()).monospace());
        }
        ColumnId::Bitrate => {
            ui.label(egui::RichText::new(track.properties.formatted_bitrate()).monospace());
        }
        ColumnId::Format => {
            ui.label(&track.properties.format_name);
        }
        ColumnId::TagTypes => {
            ui.label(egui::RichText::new(&track.tag_summary).small());
        }
    }
}

fn render_tag_cell(
    ui: &mut egui::Ui,
    s: &Strings,
    track: &Track,
    key: FieldKey,
    dirty_color: egui::Color32,
    monospace: bool,
) {
    let val = track.current_tags.get(key);
    let mut rt = egui::RichText::new(val);
    if monospace {
        rt = rt.monospace();
    }
    if track.is_field_dirty(key) {
        ui.label(rt.color(dirty_color)).on_hover_ui(|ui| {
            let orig = track.original_tags.get(key);
            ui.label(format!("{} \"{orig}\"", s.table_diff_original));
        });
    } else {
        ui.label(rt);
    }
}

