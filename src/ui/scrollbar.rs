use std::hash::Hash;

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Id, IdSalt, Pos2, Rect, Sense, Stroke, StrokeKind,
    UiBuilder, pos2, scroll_area::{ScrollAreaOutput, ScrollBarVisibility}, vec2,
};

pub const KRATE_SCROLLBAR_GUTTER: f32 = 13.0;
const RAIL_WIDTH_IDLE: f32 = 7.5;
const RAIL_WIDTH_HOVER: f32 = 9.0;
const MIN_THUMB_LEN: f32 = 24.0;

/// Configures egui's built-in `ScrollStyle` for internal popups (ComboBox, multiline TextEdit).
pub fn configure_krate_scroll_style(scroll: &mut egui::style::ScrollStyle) {
    scroll.floating = true;
    scroll.floating_width = 5.0;
    scroll.floating_allocated_width = 8.0;
    scroll.bar_width = 9.0;
    scroll.bar_inner_margin = 3.0;
    scroll.bar_outer_margin = 2.0;
    scroll.handle_min_length = 22.0;
    scroll.foreground_color = true;
    scroll.dormant_background_opacity = 0.25;
    scroll.active_background_opacity = 0.55;
    scroll.interact_background_opacity = 0.85;
    scroll.dormant_handle_opacity = 0.55;
    scroll.active_handle_opacity = 0.85;
    scroll.interact_handle_opacity = 1.0;
}

/// Prepared vertical scroll state for `TableBuilder` with Krate scrollbar gutter reservation.
pub struct KrateTableScrollCtx {
    scroll_key: Id,
    outer_right: f32,
    was_scrollable: bool,
    pub max_table_rect: Rect,
    pub pending_offset_y: Option<f32>,
}

impl KrateTableScrollCtx {
    pub fn prepare(ui: &egui::Ui, id_salt: impl Hash + std::fmt::Debug) -> Self {
        let outer_avail = ui.available_rect_before_wrap();
        let scroll_key = ui.make_persistent_id(IdSalt::new(&id_salt));
        let was_scrollable = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(scroll_key.with("has_bar")).unwrap_or(false));
        let pending_offset_y = ui
            .ctx()
            .data_mut(|d| d.remove_temp::<f32>(scroll_key.with("pending_y")));
        let max_x = if was_scrollable {
            (outer_avail.max.x - KRATE_SCROLLBAR_GUTTER).max(outer_avail.min.x + 60.0)
        } else {
            outer_avail.max.x
        };
        Self {
            scroll_key,
            outer_right: outer_avail.max.x,
            was_scrollable,
            max_table_rect: Rect::from_min_max(outer_avail.min, pos2(max_x, outer_avail.max.y)),
            pending_offset_y,
        }
    }

    pub fn finish<R>(self, ui: &mut egui::Ui, out: &ScrollAreaOutput<R>) {
        finish_krate_vscrollbar(ui, self.scroll_key, self.was_scrollable, self.outer_right, out);
    }
}

/// Renders a vertical `ScrollArea` using the custom Krate-styled scrollbar.
pub fn krate_scroll_vertical<R>(
    ui: &mut egui::Ui,
    id_salt: impl Hash + std::fmt::Debug,
    max_height: Option<f32>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> ScrollAreaOutput<R> {
    let outer_avail = ui.available_rect_before_wrap();
    let salt_ref = &id_salt;
    let scroll_key = ui.make_persistent_id(IdSalt::new(salt_ref));
    let was_scrollable = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(scroll_key.with("has_bar")).unwrap_or(false));
    let pending_y = ui
        .ctx()
        .data_mut(|d| d.remove_temp::<f32>(scroll_key.with("pending_y")));

    let content_max_x = if was_scrollable {
        (outer_avail.max.x - KRATE_SCROLLBAR_GUTTER).max(outer_avail.min.x + 40.0)
    } else {
        outer_avail.max.x
    };
    let content_rect = Rect::from_min_max(outer_avail.min, pos2(content_max_x, outer_avail.max.y));

    let scope = ui.scope_builder(UiBuilder::new().max_rect(content_rect), |ui| {
        let mut area = egui::ScrollArea::vertical()
            .id_salt(IdSalt::new(salt_ref))
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden);
        if let Some(mh) = max_height {
            area = area.max_height(mh);
        }
        if let Some(y) = pending_y {
            area = area.vertical_scroll_offset(y);
        }
        area.show(ui, add_contents)
    });

    let out = scope.inner;
    finish_krate_vscrollbar(ui, scroll_key, was_scrollable, outer_avail.max.x, &out);
    out
}

fn finish_krate_vscrollbar<R>(
    ui: &mut egui::Ui,
    scroll_key: Id,
    was_scrollable: bool,
    outer_right: f32,
    out: &ScrollAreaOutput<R>,
) {
    let viewport_h = out.inner_rect.height();
    let content_h = out.content_size.y;
    let max_offset = (content_h - viewport_h).max(0.0);
    let is_scrollable = max_offset > 0.5 && viewport_h > 8.0;

    if is_scrollable != was_scrollable {
        ui.ctx()
            .data_mut(|d| d.insert_temp(scroll_key.with("has_bar"), is_scrollable));
        ui.ctx().request_repaint();
    }

    if !is_scrollable {
        ui.ctx()
            .data_mut(|d| d.remove_temp::<f32>(scroll_key.with("grab_offset")));
        return;
    }

    let rail_left = (out.inner_rect.right() + 3.0)
        .min(outer_right - 10.0)
        .max(out.inner_rect.left());
    let hit_rect = Rect::from_min_max(
        pos2(rail_left, out.inner_rect.top()),
        pos2(rail_left + 9.0, out.inner_rect.bottom()),
    );

    if ui.is_rect_visible(hit_rect) {
        ui.expand_to_include_rect(hit_rect);
        interact_and_paint_vscrollbar(
            ui,
            scroll_key,
            hit_rect,
            viewport_h,
            content_h,
            out.state.clamped_offset().y,
        );
    }
}

fn interact_and_paint_vscrollbar(
    ui: &mut egui::Ui,
    scroll_key: Id,
    hit_rect: Rect,
    viewport_h: f32,
    content_h: f32,
    offset_y: f32,
) {
    let max_offset = (content_h - viewport_h).max(0.0);
    let mut resp = ui.interact(
        hit_rect,
        scroll_key.with("krate_vbar"),
        Sense::click_and_drag(),
    );
    let is_active = resp.is_pointer_button_down_on() || resp.dragged();
    resp = resp.on_hover_cursor(if is_active {
        CursorIcon::Grabbing
    } else {
        CursorIcon::Grab
    });

    let is_hovered = resp.hovered() || is_active;
    let hover_t = ui.ctx().animate_bool(scroll_key.with("hover_anim"), is_hovered);
    let active_t = ui.ctx().animate_bool(scroll_key.with("active_anim"), is_active);

    let rail_w = egui::lerp(RAIL_WIDTH_IDLE..=RAIL_WIDTH_HOVER, hover_t);
    let pad_y = if hit_rect.height() > 14.0 { 1.5 } else { 0.0 };
    let cx = hit_rect.center().x;
    let track_rect = Rect::from_min_max(
        pos2(cx - rail_w * 0.5, hit_rect.top() + pad_y),
        pos2(cx + rail_w * 0.5, hit_rect.bottom() - pad_y),
    );

    let thumb_h = ((viewport_h / content_h) * track_rect.height())
        .clamp(MIN_THUMB_LEN.min(track_rect.height()), track_rect.height());
    let travel = (track_rect.height() - thumb_h).max(0.0);
    let offset_ratio = if max_offset > 0.0 {
        (offset_y / max_offset).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let current_thumb_top = track_rect.top() + offset_ratio * travel;
    let current_thumb_rect =
        Rect::from_min_size(pos2(track_rect.left(), current_thumb_top), vec2(track_rect.width(), thumb_h));

    let grab_id = scroll_key.with("grab_offset");
    let visual_thumb_top = if is_active
        && let Some(pointer) = resp.interact_pointer_pos()
    {
        let grab = ui.ctx().data_mut(|d| {
            if let Some(v) = d.get_temp::<f32>(grab_id) {
                v
            } else {
                let v = if current_thumb_rect.y_range().contains(pointer.y) {
                    pointer.y - current_thumb_rect.top()
                } else {
                    thumb_h * 0.5
                };
                d.insert_temp(grab_id, v);
                v
            }
        });
        let new_top = (pointer.y - grab).clamp(track_rect.top(), track_rect.bottom() - thumb_h);
        let new_offset = if travel > 0.0 {
            ((new_top - track_rect.top()) / travel) * max_offset
        } else {
            0.0
        };
        ui.ctx()
            .data_mut(|d| d.insert_temp(scroll_key.with("pending_y"), new_offset));
        ui.ctx().request_repaint();
        new_top
    } else {
        ui.ctx().data_mut(|d| d.remove_temp::<f32>(grab_id));
        if resp.hovered() {
            let wheel_dy = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel_dy.abs() > 0.1 {
                let next_y = (offset_y - wheel_dy).clamp(0.0, max_offset);
                ui.ctx()
                    .data_mut(|d| d.insert_temp(scroll_key.with("pending_y"), next_y));
                ui.ctx().request_repaint();
            }
        }
        current_thumb_top
    };

    paint_krate_vscrollbar(
        ui,
        track_rect,
        visual_thumb_top,
        thumb_h,
        hover_t,
        active_t,
    );
}

fn paint_krate_vscrollbar(
    ui: &egui::Ui,
    track_rect: Rect,
    thumb_top: f32,
    thumb_h: f32,
    hover_t: f32,
    active_t: f32,
) {
    let painter = ui.painter();
    let dark = ui.visuals().dark_mode;

    let (rail_fill, rail_border) = if dark {
        let fill = Color32::from_rgba_unmultiplied(7, 11, 19, 225);
        let border = Color32::from_rgb(28, 42, 66)
            .lerp_to_gamma(Color32::from_rgb(52, 82, 128), hover_t)
            .lerp_to_gamma(Color32::from_rgb(84, 138, 206), active_t);
        (fill, border)
    } else {
        let fill = Color32::from_rgba_unmultiplied(226, 232, 241, 230);
        let border = Color32::from_rgb(192, 204, 222)
            .lerp_to_gamma(Color32::from_rgb(132, 162, 204), hover_t)
            .lerp_to_gamma(Color32::from_rgb(56, 118, 194), active_t);
        (fill, border)
    };

    let rail_radius = CornerRadius::same(4);
    painter.rect_filled(track_rect, rail_radius, rail_fill);
    painter.rect_stroke(
        track_rect,
        rail_radius,
        Stroke::new(1.0, rail_border),
        StrokeKind::Inside,
    );

    if track_rect.height() >= 36.0 {
        let tick_half = (track_rect.width() * 0.22).max(1.2);
        let cx = track_rect.center().x;
        let tick_color = if dark {
            Color32::from_rgba_unmultiplied(68, 96, 138, 95)
        } else {
            Color32::from_rgba_unmultiplied(150, 166, 190, 120)
        };
        painter.line_segment(
            [
                pos2(cx - tick_half, track_rect.top() + 2.5),
                pos2(cx + tick_half, track_rect.top() + 2.5),
            ],
            Stroke::new(1.0, tick_color),
        );
        painter.line_segment(
            [
                pos2(cx - tick_half, track_rect.bottom() - 2.5),
                pos2(cx + tick_half, track_rect.bottom() - 2.5),
            ],
            Stroke::new(1.0, tick_color),
        );
    }

    let thumb_rect = Rect::from_min_max(
        pos2(track_rect.left() + 1.0, thumb_top + 0.5),
        pos2(track_rect.right() - 1.0, thumb_top + thumb_h - 0.5),
    );
    if thumb_rect.height() <= 2.0 || thumb_rect.width() <= 2.0 {
        return;
    }

    let (thumb_fill, thumb_border, glint_color) = if dark {
        let fill = Color32::from_rgb(33, 50, 78)
            .lerp_to_gamma(Color32::from_rgb(48, 82, 132), hover_t)
            .lerp_to_gamma(Color32::from_rgb(56, 94, 150), active_t);
        let border = Color32::from_rgb(66, 102, 154)
            .lerp_to_gamma(Color32::from_rgb(96, 170, 255), hover_t)
            .lerp_to_gamma(Color32::from_rgb(235, 175, 72), active_t);
        let glint = Color32::from_rgba_unmultiplied(150, 205, 255, 75);
        (fill, border, glint)
    } else {
        let fill = Color32::from_rgb(168, 184, 206)
            .lerp_to_gamma(Color32::from_rgb(112, 150, 204), hover_t)
            .lerp_to_gamma(Color32::from_rgb(56, 118, 194), active_t);
        let border = Color32::from_rgb(134, 154, 184)
            .lerp_to_gamma(Color32::from_rgb(56, 118, 194), hover_t)
            .lerp_to_gamma(Color32::from_rgb(218, 144, 34), active_t);
        let glint = Color32::from_rgba_unmultiplied(255, 255, 255, 115);
        (fill, border, glint)
    };

    let thumb_radius = CornerRadius::same(3);
    painter.rect_filled(thumb_rect, thumb_radius, thumb_fill);
    painter.rect_stroke(
        thumb_rect,
        thumb_radius,
        Stroke::new(1.0, thumb_border),
        StrokeKind::Inside,
    );

    if thumb_rect.height() >= 14.0 {
        painter.line_segment(
            [
                pos2(thumb_rect.left() + 1.5, thumb_rect.top() + 1.2),
                pos2(thumb_rect.right() - 1.5, thumb_rect.top() + 1.2),
            ],
            Stroke::new(1.0, glint_color),
        );
    }

    // Three crate-slat grip ribs echoing Krate's stacked crate & blue-to-amber waveform motif.
    if thumb_rect.height() >= 24.0 {
        let cy = thumb_rect.center().y;
        let slat_half = (thumb_rect.width() * 0.28).max(1.4);
        let cx = thumb_rect.center().x;

        let (top_rib, mid_rib, bot_rib) = if dark {
            let idle = Color32::from_rgba_unmultiplied(120, 166, 224, 175);
            let hover = Color32::from_rgb(144, 208, 255);
            let base = idle.lerp_to_gamma(hover, hover_t);
            let amber = Color32::from_rgb(238, 178, 74);
            (
                base,
                base.lerp_to_gamma(Color32::from_rgb(186, 198, 164), active_t),
                base.lerp_to_gamma(amber, active_t),
            )
        } else {
            let idle = Color32::from_rgba_unmultiplied(245, 249, 255, 210);
            let amber = Color32::from_rgb(255, 212, 128);
            (
                idle,
                idle.lerp_to_gamma(Color32::from_rgb(255, 232, 185), active_t),
                idle.lerp_to_gamma(amber, active_t),
            )
        };

        for (dy, color) in [(-3.0, top_rib), (0.0, mid_rib), (3.0, bot_rib)] {
            painter.line_segment(
                [Pos2::new(cx - slat_half, cy + dy), Pos2::new(cx + slat_half, cy + dy)],
                Stroke::new(1.1, color),
            );
        }
    }
}

