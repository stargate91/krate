use std::collections::HashSet;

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

fn closed_layers_id() -> egui::Id {
    egui::Id::unique("krate_closed_modal_layers")
}

fn mark_krate_window_open(ctx: &egui::Context, layer_id: egui::LayerId, is_open: bool) {
    ctx.data_mut(|d| {
        let closed = d.get_temp_mut_or_default::<HashSet<egui::LayerId>>(closed_layers_id());
        if is_open {
            closed.remove(&layer_id);
        } else {
            closed.insert(layer_id);
        }
    });
}

fn is_top_open_krate_window(ctx: &egui::Context, layer_id: egui::LayerId) -> bool {
    let top = ctx.data(|d| {
        let closed = d.get_temp::<HashSet<egui::LayerId>>(closed_layers_id());
        ctx.memory(|m| {
            m.layer_ids()
                .filter(|l| {
                    l.order == egui::Order::Middle
                        && m.areas().is_visible(l)
                        && !closed.as_ref().is_some_and(|c| c.contains(l))
                })
                .last()
        })
    });
    top == Some(layer_id)
}

fn krate_window_frame(
    ctx: &egui::Context,
    tokens: &rack_ui::ThemeTokens,
    maximized: bool,
) -> egui::Frame {
    let shadow = if maximized {
        egui::Shadow::NONE
    } else if tokens.is_dark {
        egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: egui::Color32::from_black_alpha(115),
        }
    } else {
        egui::Shadow {
            offset: [0, 6],
            blur: 16,
            spread: 0,
            color: egui::Color32::from_black_alpha(38),
        }
    };
    let corner_radius = if maximized {
        egui::CornerRadius::ZERO
    } else {
        egui::CornerRadius::same(6)
    };
    egui::Frame::window(&ctx.style_of(ctx.theme()))
        .fill(tokens.bg_surface)
        .stroke(egui::Stroke::new(1.0, tokens.border_subtle))
        .corner_radius(corner_radius)
        .shadow(shadow)
        .inner_margin(egui::Margin::same(1))
}

fn modal_close_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    hover_accent: egui::Color32,
    ink: egui::Color32,
) -> egui::Response {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let (r, resp) = child.allocate_exact_size(rect.size(), egui::Sense::click());
    if resp.hovered() {
        child
            .painter()
            .rect_filled(r, 4.0, hover_accent.gamma_multiply(0.24));
    }
    let c = r.center();
    let d = 3.8;
    let col = if resp.hovered() { hover_accent } else { ink };
    let stroke = egui::Stroke::new(1.3, col);
    child
        .painter()
        .line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], stroke);
    child
        .painter()
        .line_segment([c + egui::vec2(-d, d), c + egui::vec2(d, -d)], stroke);
    resp
}

fn modal_maximize_button(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    maximized: bool,
    hover_accent: egui::Color32,
    ink: egui::Color32,
) -> egui::Response {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let (r, resp) = child.allocate_exact_size(rect.size(), egui::Sense::click());
    if resp.hovered() {
        child
            .painter()
            .rect_filled(r, 4.0, hover_accent.gamma_multiply(0.20));
    }
    let c = r.center();
    let col = if resp.hovered() { hover_accent } else { ink };
    let stroke = egui::Stroke::new(1.2, col);
    if maximized {
        let front = egui::Rect::from_center_size(c + egui::vec2(-1.0, 1.0), egui::Vec2::splat(6.8));
        let back = egui::Rect::from_center_size(c + egui::vec2(1.2, -1.2), egui::Vec2::splat(6.8));
        child.painter().line_segment(
            [egui::pos2(back.left() + 1.2, back.top()), back.right_top()],
            stroke,
        );
        child.painter().line_segment(
            [back.right_top(), egui::pos2(back.right(), back.bottom() - 1.2)],
            stroke,
        );
        child
            .painter()
            .rect_stroke(front, 0.5, stroke, egui::StrokeKind::Inside);
    } else {
        let sq = egui::Rect::from_center_size(c, egui::Vec2::splat(8.0));
        child
            .painter()
            .rect_stroke(sq, 0.5, stroke, egui::StrokeKind::Inside);
    }
    resp
}

fn draw_panel_header_bar(
    ui: &mut egui::Ui,
    tokens: &rack_ui::ThemeTokens,
    title: &str,
    min_slot_w: f32,
    maximized: bool,
    maximizable: bool,
    closable: bool,
) -> (bool, bool) {
    let mut close_clicked = false;
    let mut toggle_maximize = false;

    let (_, slot) = ui.allocate_space(egui::vec2(min_slot_w.max(180.0), 30.0));
    let bar_rect = egui::Rect::from_min_max(
        egui::pos2(ui.max_rect().left(), slot.top()),
        egui::pos2(ui.max_rect().right(), slot.bottom()),
    );
    ui.painter().rect_filled(
        bar_rect,
        if maximized {
            egui::CornerRadius::ZERO
        } else {
            egui::CornerRadius {
                nw: 5,
                ne: 5,
                sw: 0,
                se: 0,
            }
        },
        tokens.bg_header,
    );
    ui.painter().hline(
        bar_rect.left()..=bar_rect.right(),
        bar_rect.bottom(),
        egui::Stroke::new(1.0, tokens.border_subtle),
    );

    let mut buttons_left = bar_rect.right() - 8.0;
    if closable {
        let close_rect = egui::Rect::from_center_size(
            egui::pos2(bar_rect.right() - 18.0, bar_rect.center().y),
            egui::Vec2::splat(20.0),
        );
        if modal_close_button(ui, close_rect, tokens.danger, tokens.text_primary)
            .on_hover_text("Close")
            .clicked()
        {
            close_clicked = true;
        }
        buttons_left = close_rect.left();
    }

    if maximizable {
        let center_x = if closable {
            bar_rect.right() - 42.0
        } else {
            bar_rect.right() - 18.0
        };
        let max_rect = egui::Rect::from_center_size(
            egui::pos2(center_x, bar_rect.center().y),
            egui::Vec2::splat(20.0),
        );
        let max_tip = if maximized { "Restore" } else { "Maximize" };
        if modal_maximize_button(ui, max_rect, maximized, tokens.accent, tokens.text_primary)
            .on_hover_text(max_tip)
            .clicked()
        {
            toggle_maximize = true;
        }
        buttons_left = max_rect.left();

        let bar_hit_rect = egui::Rect::from_min_max(
            bar_rect.min,
            egui::pos2(
                (buttons_left - 4.0).max(bar_rect.left() + 20.0),
                bar_rect.bottom(),
            ),
        );
        // Check double-click via pointer input instead of ui.interact(Sense::click()) so
        // egui::Window's underlying Area drag handler moves the window cleanly on titlebar drag.
        if ui.rect_contains_pointer(bar_hit_rect)
            && ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary))
        {
            toggle_maximize = true;
        }
    }

    let title_rect = egui::Rect::from_min_max(
        egui::pos2(bar_rect.left() + 10.0, bar_rect.top() + 4.0),
        egui::pos2(
            (buttons_left - 6.0).max(bar_rect.left() + 40.0),
            bar_rect.bottom() - 4.0,
        ),
    );
    let mut title_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(title_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    title_ui.set_clip_rect(title_rect);
    let (pill, _) = title_ui.allocate_exact_size(egui::vec2(3.0, 14.0), egui::Sense::hover());
    title_ui.painter().rect_filled(pill, 1.5, tokens.accent);
    title_ui.add_space(4.0);
    title_ui.add(
        egui::Label::new(
            egui::RichText::new(title)
                .font(rack_ui::semibold_font(12.5))
                .color(tokens.text_primary),
        )
        .truncate()
        .selectable(false),
    );

    (close_clicked, toggle_maximize)
}

/// Floating window styled with Krate's `rack-ui` custom titlebar chrome.
#[must_use]
pub struct KrateWindow<'a> {
    id_salt: String,
    title: String,
    open: &'a mut bool,
    default_size: Option<[f32; 2]>,
    min_size: [f32; 2],
    max_size: [f32; 2],
    default_pos: Option<egui::Pos2>,
    anchor: Option<(egui::Align2, egui::Vec2)>,
    resizable: bool,
    maximizable: bool,
    auto_sized: bool,
    min_body_width: Option<f32>,
    max_body_width: Option<f32>,
}

impl<'a> KrateWindow<'a> {
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        if !resizable {
            self.maximizable = false;
        }
        self
    }

    pub fn maximizable(mut self, maximizable: bool) -> Self {
        self.maximizable = maximizable;
        self
    }

    pub fn max_size(mut self, max_size: egui::Vec2) -> Self {
        self.max_size = [max_size.x, max_size.y];
        self
    }

    pub fn default_pos(mut self, pos: egui::Pos2) -> Self {
        self.default_pos = Some(pos);
        self.anchor = None;
        self
    }

    pub fn anchor(mut self, align: egui::Align2, offset: egui::Vec2) -> Self {
        self.anchor = Some((align, offset));
        self.default_pos = None;
        self
    }

    pub fn body_width_bounds(mut self, min_w: Option<f32>, max_w: Option<f32>) -> Self {
        self.min_body_width = min_w;
        self.max_body_width = max_w;
        self
    }

    pub fn show(self, ctx: &egui::Context, add_contents: impl FnOnce(&mut egui::Ui)) {
        if !*self.open {
            return;
        }

        let tokens = rack_ui::theme_tokens(ctx);
        let base_id = egui::Id::unique(&self.id_salt);
        let max_state_id = base_id.with("__maximized_state");
        let maximized = self.maximizable
            && ctx.data(|d| d.get_temp::<bool>(max_state_id).unwrap_or(false));
        let win_id = if maximized {
            base_id.with("__maximized_win")
        } else {
            base_id
        };

        let content_rect = ctx.content_rect();
        let mut win = egui::Window::new(&self.title)
            .id(win_id)
            .title_bar(false)
            .collapsible(false)
            .constrain(true);

        if maximized {
            win = win
                .fixed_rect(content_rect)
                .resizable(false)
                .movable(false)
                .min_size(content_rect.size())
                .max_size(content_rect.size())
                .frame(krate_window_frame(ctx, &tokens, true));
        } else {
            win = win
                .resizable(self.resizable)
                .max_size(self.max_size)
                .frame(krate_window_frame(ctx, &tokens, false));
            if self.auto_sized {
                win = win.auto_sized();
            } else {
                win = win.min_size(self.min_size);
                if let Some(ds) = self.default_size {
                    win = win.default_size(ds);
                }
            }
            if let Some(pos) = self.default_pos {
                win = win.default_pos(pos);
            } else if let Some((align, offset)) = self.anchor {
                win = win.anchor(align, offset);
            }
        }

        let min_slot_w = self
            .min_body_width
            .map(|w| w + 24.0)
            .unwrap_or(if self.auto_sized { 240.0 } else { 180.0 });
        let any_popup_open = egui::Popup::is_any_open(ctx);
        let mut close_clicked = false;
        let mut toggle_maximize = false;

        let win_resp = win.show(ctx, |ui| {
            let prev_spacing = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing.y = 0.0;

            let (c, m) = draw_panel_header_bar(
                ui,
                &tokens,
                &self.title,
                min_slot_w,
                maximized,
                self.maximizable,
                true,
            );
            close_clicked = c;
            toggle_maximize = m;

            ui.spacing_mut().item_spacing = prev_spacing;
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    if let Some(min_w) = self.min_body_width {
                        ui.set_min_width(min_w);
                    }
                    if let Some(max_w) = self.max_body_width {
                        ui.set_max_width(max_w);
                    }
                    add_contents(ui);
                });
        });

        if let Some(resp) = &win_resp {
            mark_krate_window_open(ctx, resp.response.layer_id, true);
            let is_top_window = is_top_open_krate_window(ctx, resp.response.layer_id);
            let escape_close = !any_popup_open
                && is_top_window
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));

            if toggle_maximize {
                mark_krate_window_open(ctx, resp.response.layer_id, false);
                ctx.data_mut(|d| d.insert_temp(max_state_id, !maximized));
                ctx.request_repaint();
            }
            if close_clicked || escape_close {
                *self.open = false;
            }
            if !*self.open {
                mark_krate_window_open(ctx, resp.response.layer_id, false);
            }
        } else if close_clicked {
            *self.open = false;
        }
    }
}

/// Creates a centered, viewport-clamped floating window with Krate's `rack-ui` titlebar chrome.
pub fn dialog_window<'a>(
    ctx: &egui::Context,
    id_salt: &str,
    title: impl Into<String>,
    open: &'a mut bool,
    default_size: [f32; 2],
    min_size: [f32; 2],
) -> KrateWindow<'a> {
    let screen = ctx.content_rect();
    let max_size = screen.size() * 0.94;
    let clamped_default = egui::vec2(
        default_size[0].min(max_size.x.max(min_size[0])),
        default_size[1].min(max_size.y.max(min_size[1])),
    );
    let default_pos = screen.center() - clamped_default * 0.5;
    KrateWindow {
        id_salt: id_salt.to_string(),
        title: title.into(),
        open,
        default_size: Some([clamped_default.x, clamped_default.y]),
        min_size,
        max_size: [max_size.x, max_size.y],
        default_pos: Some(default_pos),
        anchor: None,
        resizable: true,
        maximizable: true,
        auto_sized: false,
        min_body_width: None,
        max_body_width: None,
    }
}

/// Creates a compact, content-sized floating dialog with Krate's `rack-ui` titlebar chrome.
pub fn compact_dialog_window<'a>(
    ctx: &egui::Context,
    id_salt: &str,
    title: impl Into<String>,
    open: &'a mut bool,
) -> KrateWindow<'a> {
    let max_size = ctx.content_rect().size() * 0.94;
    KrateWindow {
        id_salt: id_salt.to_string(),
        title: title.into(),
        open,
        default_size: None,
        min_size: [260.0, 90.0],
        max_size: [max_size.x, max_size.y],
        default_pos: None,
        anchor: Some((egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)),
        resizable: false,
        maximizable: false,
        auto_sized: true,
        min_body_width: None,
        max_body_width: None,
    }
}

/// Renders a backdrop-dimmed `egui::Modal` styled with Krate's `rack-ui` titlebar chrome.
pub fn show_krate_modal(
    ctx: &egui::Context,
    id_salt: &str,
    title: &str,
    backdrop_alpha: u8,
    min_width: f32,
    max_width: Option<f32>,
    mut on_close: Option<&mut bool>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let tokens = rack_ui::theme_tokens(ctx);
    let modal_id = egui::Id::unique(id_salt);
    let closable = on_close.is_some();
    let mut close_clicked = false;

    egui::Modal::new(modal_id)
        .backdrop_color(egui::Color32::from_black_alpha(backdrop_alpha))
        .frame(krate_window_frame(ctx, &tokens, false))
        .show(ctx, |ui| {
            let prev_spacing = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing.y = 0.0;
            let (c, _) = draw_panel_header_bar(
                ui,
                &tokens,
                title,
                min_width + 24.0,
                false,
                false,
                closable,
            );
            close_clicked = c;
            ui.spacing_mut().item_spacing = prev_spacing;
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_min_width(min_width);
                    if let Some(mw) = max_width {
                        ui.set_max_width(mw);
                    }
                    add_contents(ui);
                });
        });

    if close_clicked && let Some(flag) = on_close.as_deref_mut() {
        *flag = true;
    }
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
    title: impl Into<String>,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::settings::ThemeMode;
    use crate::ui::apply_theme;

    #[test]
    fn krate_window_draws_compact_header_and_drags() {
        let ctx = egui::Context::default();
        apply_theme(&ctx, ThemeMode::Dark);
        let mut open = true;
        let mut body_top = 0.0_f32;
        let mut win_rect = egui::Rect::NOTHING;

        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 800.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    dialog_window(
                        ui.ctx(),
                        "test_krate_win",
                        "Test Dialog",
                        &mut open,
                        [500.0, 320.0],
                        [320.0, 200.0],
                    )
                    .show(ui.ctx(), |ui| {
                        body_top = ui.cursor().top();
                        win_rect = ui
                            .ctx()
                            .memory(|m| m.area_rect(egui::Id::unique("test_krate_win")))
                            .unwrap_or(ui.max_rect());
                        ui.label("Body");
                    });
                },
            );
            out.textures_delta.clear();
        }

        assert!(open);
        assert!(body_top > win_rect.top());
        assert!(body_top - win_rect.top() < 64.0);
        let initial_center = win_rect.center();

        let drag_start = egui::pos2(win_rect.center().x, body_top - 27.0);
        let drag_end = drag_start + egui::vec2(40.0, 25.0);
        for events in [
            vec![egui::Event::PointerMoved(drag_start)],
            vec![egui::Event::PointerButton {
                pos: drag_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            vec![egui::Event::PointerMoved(drag_start.lerp(drag_end, 0.5))],
            vec![egui::Event::PointerMoved(drag_end)],
            vec![egui::Event::PointerButton {
                pos: drag_end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            vec![],
        ] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    dialog_window(
                        ui.ctx(),
                        "test_krate_win",
                        "Test Dialog",
                        &mut open,
                        [500.0, 320.0],
                        [320.0, 200.0],
                    )
                    .show(ui.ctx(), |ui| {
                        win_rect = ui
                            .ctx()
                            .memory(|m| m.area_rect(egui::Id::unique("test_krate_win")))
                            .unwrap_or(ui.max_rect());
                        ui.label("Body");
                    });
                },
            );
            out.textures_delta.clear();
        }
        assert!(
            (win_rect.center().x - (initial_center.x + 40.0)).abs() < 4.0
                && (win_rect.center().y - (initial_center.y + 25.0)).abs() < 4.0,
            "expected window to drag by (40, 25) from {:?}, got {:?}",
            initial_center,
            win_rect.center()
        );
    }

    #[test]
    fn escape_closes_only_topmost_krate_window() {
        let ctx = egui::Context::default();
        apply_theme(&ctx, ThemeMode::Dark);
        let mut parent_open = true;
        let mut child_open = true;

        for step in 0..3 {
            let events = if step == 2 {
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]
            } else {
                vec![]
            };
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 800.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    dialog_window(
                        ui.ctx(),
                        "parent_win",
                        "Parent",
                        &mut parent_open,
                        [600.0, 400.0],
                        [400.0, 300.0],
                    )
                    .show(ui.ctx(), |ui| {
                        ui.label("Parent");
                    });

                    compact_dialog_window(ui.ctx(), "child_win", "Child", &mut child_open)
                        .body_width_bounds(Some(280.0), None)
                        .show(ui.ctx(), |ui| {
                            ui.label("Child");
                        });
                },
            );
            out.textures_delta.clear();
        }

        assert!(parent_open, "parent must stay open when child closes");
        assert!(!child_open, "child must close on Escape");
    }
}
