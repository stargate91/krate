use eframe::egui;

use crate::core::pattern::{
    COMMON_TAG_FIELDS, EXTENDED_FIELD_SUGGESTIONS, EXTENDED_TAG_FIELDS, INFO_PLACEHOLDER_FIELDS,
    PATTERN_FUNCTION_SNIPPETS,
};
use crate::ui::combo_input::combo_text_input;
use crate::ui::scrollbar::{krate_scroll_vertical, krate_scroll_vertical_fill};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternHelperKind {
    FullTagsAndFunctions,
    ExtractTagFields,
    PositionalRename,
}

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

/// Renders an Mp3tag-style editable `Field:` combo box (`combo_text_input`) with optional
/// special targets (`_ALL`, `_TAG`, `_FILENAME`, `_DIRECTORY`) at the top followed by the
/// full alphabetical uppercase catalog of tag field names.
pub fn render_mp3tag_field_combo(
    ui: &mut egui::Ui,
    id_salt: &str,
    width: f32,
    value: &mut String,
    special_tokens: &[&str],
    hint: &str,
) -> egui::Response {
    let current = value.clone();
    let mut picked: Option<String> = None;
    let resp = combo_text_input(
        ui,
        ui.make_persistent_id(id_salt),
        value,
        Some(width),
        Some(hint),
        "Select target field",
        width.max(220.0),
        |ui, popup_w| {
            let row_w = (popup_w - 16.0).max(160.0);
            krate_scroll_vertical(ui, (id_salt, "mp3tag_field_scroll"), Some(300.0), |ui| {
                if !special_tokens.is_empty() {
                    for &tok in special_tokens {
                        if ui
                            .add(
                                egui::Button::selectable(
                                    current.eq_ignore_ascii_case(tok),
                                    tok,
                                )
                                .min_size(egui::vec2(row_w, 20.0)),
                            )
                            .clicked()
                        {
                            picked = Some(tok.to_string());
                            ui.close();
                        }
                    }
                    ui.separator();
                }
                for &field in EXTENDED_TAG_FIELDS {
                    let upper = field.to_ascii_uppercase();
                    if ui
                        .add(
                            egui::Button::selectable(
                                current.eq_ignore_ascii_case(&upper),
                                &upper,
                            )
                            .min_size(egui::vec2(row_w, 20.0)),
                        )
                        .clicked()
                    {
                        picked = Some(upper);
                        ui.close();
                    }
                }
            });
        },
    );
    if let Some(p) = picked {
        *value = p;
    }
    resp
}

pub fn format_string_field(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    width: f32,
    pattern_history: &[String],
    favorite_patterns: &mut Vec<String>,
) {
    format_pattern_field_with_kind(
        ui,
        id_salt,
        value,
        width,
        pattern_history,
        favorite_patterns,
        PatternHelperKind::FullTagsAndFunctions,
    );
}

pub fn format_pattern_field_with_kind(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &mut String,
    width: f32,
    pattern_history: &[String],
    favorite_patterns: &mut Vec<String>,
    helper_kind: PatternHelperKind,
) -> egui::Response {
    let edit_id = ui.make_persistent_id(id_salt);
    let mut insert_req: Option<(String, usize)> = None;
    let mut picked_pattern: Option<String> = None;
    let mut save_current = false;
    let current_trimmed = value.trim().to_string();
    let helper_w = 24.0;
    let combo_w = (width - helper_w - 4.0).max(120.0);

    let edit_resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let resp = combo_text_input(
                ui,
                edit_id,
                value,
                Some(combo_w),
                None,
                "History & Favorites",
                combo_w.max(240.0),
                |ui, popup_w| {
                    let row_w = (popup_w - 16.0).max(180.0);
                    if !favorite_patterns.is_empty() {
                        let mut remove_idx: Option<usize> = None;
                        for (idx, fav) in favorite_patterns.clone().into_iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::selectable(false, format!("★ {fav}"))
                                            .truncate()
                                            .min_size(egui::vec2((row_w - 24.0).max(120.0), 20.0)),
                                    )
                                    .clicked()
                                {
                                    picked_pattern = Some(fav);
                                    ui.close();
                                }
                                if ui.small_button("×").on_hover_text("Remove favorite").clicked() {
                                    remove_idx = Some(idx);
                                }
                            });
                        }
                        if let Some(i) = remove_idx {
                            favorite_patterns.remove(i);
                        }
                        ui.separator();
                    }

                    if !pattern_history.is_empty() {
                        krate_scroll_vertical(
                            ui,
                            (id_salt, "fmt_hist_scroll"),
                            Some(220.0),
                            |ui| {
                                for hist in pattern_history {
                                    if ui
                                        .add(
                                            egui::Button::selectable(false, hist)
                                                .truncate()
                                                .min_size(egui::vec2(row_w, 20.0)),
                                        )
                                        .clicked()
                                    {
                                        picked_pattern = Some(hist.clone());
                                        ui.close();
                                    }
                                }
                            },
                        );
                        ui.separator();
                    }

                    if !current_trimmed.is_empty()
                        && !favorite_patterns.iter().any(|f| f == &current_trimmed)
                        && ui.button("+ Save to Favorites").clicked()
                    {
                        save_current = true;
                        ui.close();
                    }
                    if favorite_patterns.is_empty()
                        && pattern_history.is_empty()
                        && current_trimmed.is_empty()
                    {
                        ui.label(
                            egui::RichText::new("No pattern history yet.")
                                .small()
                                .color(ui.visuals().weak_text_color()),
                        );
                    }
                },
            );

            ui.menu_button("▸", |ui| {
                ui.set_min_width(195.0);
                match helper_kind {
                    PatternHelperKind::FullTagsAndFunctions => {
                        for &field in COMMON_TAG_FIELDS {
                            if ui.button(field).clicked() {
                                insert_req = Some((format!("%{field}%"), 0));
                                ui.close();
                            }
                        }
                        ui.separator();
                        ui.menu_button("Extended fields", |ui| {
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
                        ui.menu_button("Information fields", |ui| {
                            ui.set_min_width(200.0);
                            krate_scroll_vertical(ui, (id_salt, "fmt_info_fields"), Some(400.0), |ui| {
                                for &field in INFO_PLACEHOLDER_FIELDS {
                                    if ui.button(field).clicked() {
                                        insert_req = Some((format!("%_{field}%"), 0));
                                        ui.close();
                                    }
                                }
                            });
                        });
                        ui.menu_button("Functions", |ui| {
                            ui.set_min_width(210.0);
                            krate_scroll_vertical(ui, (id_salt, "fmt_functions"), Some(380.0), |ui| {
                                for &(label, snippet, cursor_back) in PATTERN_FUNCTION_SNIPPETS {
                                    if ui.button(label).clicked() {
                                        insert_req = Some((snippet.to_string(), cursor_back));
                                        ui.close();
                                    }
                                }
                            });
                        });
                    }
                    PatternHelperKind::ExtractTagFields => {
                        for &field in COMMON_TAG_FIELDS {
                            if ui.button(field).clicked() {
                                insert_req = Some((format!("%{field}%"), 0));
                                ui.close();
                            }
                        }
                        if ui.button("dummy").clicked() {
                            insert_req = Some(("%dummy%".to_string(), 0));
                            ui.close();
                        }
                        ui.separator();
                        ui.menu_button("Extended fields", |ui| {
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
                    }
                    PatternHelperKind::PositionalRename => {
                        ui.menu_button("Placeholders (%1..%9)", |ui| {
                            for n in 1..=9 {
                                let tok = format!("%{n}");
                                if ui.button(&tok).clicked() {
                                    insert_req = Some((tok, 0));
                                    ui.close();
                                }
                            }
                        });
                        ui.separator();
                        for &field in COMMON_TAG_FIELDS {
                            if ui.button(field).clicked() {
                                insert_req = Some((format!("%{field}%"), 0));
                                ui.close();
                            }
                        }
                        ui.menu_button("Extended fields", |ui| {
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
                    }
                }
            })
            .response
            .on_hover_text("Insert field or function");

            resp
        })
        .inner;

    if let Some(p) = picked_pattern {
        *value = p;
    }
    if save_current && !current_trimmed.is_empty() {
        favorite_patterns.push(current_trimmed);
    }
    if let Some((snippet, cursor_back)) = insert_req {
        insert_snippet_into_text_edit(ui.ctx(), edit_id, value, &snippet, cursor_back);
    }
    edit_resp
}

/// Renders a right-aligned dialog footer row (`right_to_left` layout; add rightmost button first).
pub fn dialog_footer(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add_contents);
}
