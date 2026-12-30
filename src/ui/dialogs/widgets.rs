use eframe::egui;

use crate::core::pattern::{
    COMMON_TAG_FIELDS, EXTENDED_FIELD_SUGGESTIONS, EXTENDED_TAG_FIELDS, INFO_PLACEHOLDER_FIELDS,
    PATTERN_FUNCTION_SNIPPETS,
};
use crate::ui::scrollbar::{krate_scroll_vertical, krate_scroll_vertical_fill};

pub struct PreviewCache<K, V> {
    key: Option<K>,
    value: Option<V>,
}

impl<K, V> Default for PreviewCache<K, V> {
    fn default() -> Self {
        Self {
            key: None,
            value: None,
        }
    }
}

impl<K: PartialEq, V> PreviewCache<K, V> {
    pub fn get_or_compute(&mut self, key: K, compute: impl FnOnce() -> V) -> &V {
        if self.key.as_ref() != Some(&key) || self.value.is_none() {
            self.value = Some(compute());
            self.key = Some(key);
        }
        self.value.as_ref().expect("preview cache populated")
    }
}

/// Creates a centered, viewport-clamped `egui::Window` with consistent sizing constraints.
pub fn dialog_window<'a>(
    ctx: &egui::Context,
    id_salt: &str,
    title: impl Into<egui::WidgetText>,
    open: &'a mut bool,
    default_size: [f32; 2],
    min_size: [f32; 2],
) -> egui::Window<'a> {
    let screen = ctx.content_rect();
    let max_size = screen.size() * 0.94;
    let clamped_default = egui::vec2(
        default_size[0].min(max_size.x.max(min_size[0])),
        default_size[1].min(max_size.y.max(min_size[1])),
    );
    let default_pos = screen.center() - clamped_default * 0.5;
    egui::Window::new(title)
        .id(egui::Id::unique(id_salt))
        .open(open)
        .default_pos(default_pos)
        .default_size(clamped_default)
        .min_size(min_size)
        .max_size(max_size)
        .resizable(true)
}

/// Docks a bottom footer panel inside a dialog window before rendering its expanding body,
/// subtracting the exact footer height from `ui.available_height()` so panels never grow frame-by-frame.
pub fn dialog_bottom_panel(
    ui: &mut egui::Ui,
    id_salt: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    egui::Panel::bottom(id_salt)
        .frame(egui::Frame::NONE)
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.separator();
            add_contents(ui);
        });
}

/// Renders a viewport-clamped, resizable modal dialog window with a docked bottom footer.
///
/// Docking the footer via `Panel::bottom` BEFORE evaluating `body` ensures `ui.available_height()`
/// inside `body` equals the exact remaining space, preventing vertical growth feedback loops.
#[allow(clippy::too_many_arguments)]
pub fn dialog_shell<S>(
    ctx: &egui::Context,
    state: &mut S,
    id_salt: &str,
    title: impl Into<egui::WidgetText>,
    open: &mut bool,
    default_size: [f32; 2],
    min_size: [f32; 2],
    footer: impl FnOnce(&mut S, &mut egui::Ui),
    body: impl FnOnce(&mut S, &mut egui::Ui),
) {
    let footer_id = format!("{id_salt}_footer");
    dialog_window(ctx, id_salt, title, open, default_size, min_size).show(ctx, |ui| {
        dialog_bottom_panel(ui, &footer_id, |ui| footer(state, ui));
        body(state, ui);
    });
}

/// Fills the remaining dialog space with a bordered `Frame::group` and vertical scroll area.
pub fn dialog_scroll_box(
    ui: &mut egui::Ui,
    id_salt: &str,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let w = ui.available_width();
    let h = (ui.available_height() - 2.0).max(100.0);
    ui.allocate_ui_with_layout(
        egui::vec2(w, h),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let iw = ui.available_width();
                let ih = ui.available_height().max(80.0);
                ui.set_min_size(egui::vec2(iw, ih));
                krate_scroll_vertical_fill(ui, id_salt, ih, add_contents);
            });
        },
    );
}

pub fn common_extended_field_suggestions() -> &'static [&'static str] {
    EXTENDED_FIELD_SUGGESTIONS
}

/// Inserts `snippet` into `buf` at the `TextEdit`'s stored cursor position (or at the end),
/// placing the caret `cursor_back` characters before the end of the inserted snippet.
pub fn insert_snippet_into_text_edit(
    ctx: &egui::Context,
    text_edit_id: egui::Id,
    buf: &mut String,
    snippet: &str,
    cursor_back: usize,
) {
    let char_len = buf.chars().count();
    let (start_char, end_char): (usize, usize) = egui::TextEdit::load_state(ctx, text_edit_id)
        .and_then(|st| st.cursor.char_range())
        .map(|range| {
            let [a, b] = range.sorted_cursors();
            let ai: usize = a.index.into();
            let bi: usize = b.index.into();
            (ai.min(char_len), bi.min(char_len))
        })
        .unwrap_or((char_len, char_len));

    let byte_start = buf
        .char_indices()
        .nth(start_char)
        .map(|(i, _)| i)
        .unwrap_or(buf.len());
    let byte_end = buf
        .char_indices()
        .nth(end_char)
        .map(|(i, _)| i)
        .unwrap_or(buf.len());

    buf.replace_range(byte_start..byte_end, snippet);

    let snippet_chars = snippet.chars().count();
    let new_cursor = start_char + snippet_chars.saturating_sub(cursor_back);
    let mut state = egui::TextEdit::load_state(ctx, text_edit_id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(new_cursor),
        )));
    state.store(ctx, text_edit_id);
    ctx.memory_mut(|mem| mem.request_focus(text_edit_id));
}

pub fn format_string_field(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    width: f32,
    pattern_history: &[String],
    favorite_patterns: &mut Vec<String>,
) {
    let edit_id = ui.make_persistent_id(id_salt);
    let mut insert_req: Option<(String, usize)> = None;
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(value)
                .id(edit_id)
                .desired_width(width),
        );
        ui.menu_button("▾", |ui| {
            ui.set_min_width(240.0);
            if !favorite_patterns.is_empty() {
                ui.menu_button("Favorites", |ui| {
                    let mut remove_idx: Option<usize> = None;
                    for (idx, fav) in favorite_patterns.clone().into_iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.button(&fav).clicked() {
                                *value = fav;
                                ui.close();
                            }
                            if ui.small_button("x").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                    }
                    if let Some(i) = remove_idx {
                        favorite_patterns.remove(i);
                    }
                });
            }
            if !value.trim().is_empty()
                && !favorite_patterns.iter().any(|f| f == value.trim())
                && ui.button("+ Save current to Favorites").clicked()
            {
                favorite_patterns.push(value.trim().to_string());
                ui.close();
            }
            if !pattern_history.is_empty() {
                ui.menu_button("Recent", |ui| {
                    for hist in pattern_history {
                        if ui.button(hist).clicked() {
                            *value = hist.clone();
                            ui.close();
                        }
                    }
                });
            }
            ui.separator();
            ui.menu_button("Tag Fields (%...%)", |ui| {
                for &field in COMMON_TAG_FIELDS {
                    let tok = format!("%{field}%");
                    if ui.button(&tok).clicked() {
                        insert_req = Some((tok, 0));
                        ui.close();
                    }
                }
                ui.separator();
                ui.menu_button("Extended Tag Fields", |ui| {
                    ui.set_min_width(210.0);
                    krate_scroll_vertical(ui, (id_salt, "fmt_ext_fields"), Some(400.0), |ui| {
                        for &field in EXTENDED_TAG_FIELDS {
                            if ui.button(field).clicked() {
                                insert_req = Some((format!("%{field}%"), 0));
                                ui.close();
                            }
                        }
                    });
                });
            });
            ui.menu_button("Info Placeholders (%_*%)", |ui| {
                ui.set_min_width(200.0);
                krate_scroll_vertical(ui, (id_salt, "fmt_info_fields"), Some(400.0), |ui| {
                    for &field in INFO_PLACEHOLDER_FIELDS {
                        let tok = format!("%_{field}%");
                        if ui.button(&tok).clicked() {
                            insert_req = Some((tok, 0));
                            ui.close();
                        }
                    }
                });
            });
            ui.menu_button("Functions ($...)", |ui| {
                ui.set_min_width(210.0);
                for (label, snippet, cursor_back) in [
                    ("num(x,y) — zero-padded track", "$num(%track%,2)", 0usize),
                    ("if2(x,y) — fallback value", "$if2(%albumartist%,%artist%)", 0),
                    ("if(x,y,z) — conditional", "$if(%year%,%year% - ,)", 0),
                    ("[...] — optional block", "[%year% - ]", 0),
                ] {
                    if ui.button(label).clicked() {
                        insert_req = Some((snippet.to_string(), cursor_back));
                        ui.close();
                    }
                }
                ui.separator();
                krate_scroll_vertical(ui, (id_salt, "fmt_functions"), Some(380.0), |ui| {
                    for &(label, snippet, cursor_back) in PATTERN_FUNCTION_SNIPPETS {
                        if ui.button(label).clicked() {
                            insert_req = Some((snippet.to_string(), cursor_back));
                            ui.close();
                        }
                    }
                });
            });
        });
    });
    if let Some((snippet, cursor_back)) = insert_req {
        insert_snippet_into_text_edit(ui.ctx(), edit_id, value, &snippet, cursor_back);
    }
}

/// Renders a right-aligned dialog footer row (`right_to_left` layout; add rightmost button first).
pub fn dialog_footer(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add_contents);
}
